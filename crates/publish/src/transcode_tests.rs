#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::type_complexity
)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use coursecraft_codecs::{MaxSide, OutputQuality, PictureCodec, PictureSettings, Preset};
use coursecraft_course::{
    Course, MediaRole, MediaScope, Object, PublishSettings, visit_course_media,
};

use super::*;
use crate::tests::{fake_player, minimal_course, noisy_jpeg};

/// A noisy, opaque 64×64 PNG (large as PNG, small as JPEG).
fn noisy_png() -> Vec<u8> {
    let mut seed: u32 = 0x9e37_79b9;
    let mut rgba = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64u8 {
        for x in 0..64u8 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let noise = (seed >> 24) as u8;
            rgba.extend_from_slice(&[x.wrapping_mul(4) ^ noise, y.wrapping_mul(4), noise, 255]);
        }
    }
    coursecraft_media::encode_png_rgba(64, 64, &rgba).expect("png")
}

/// One second of a 440 Hz stereo tone as 16-bit 44.1 kHz WAV.
fn tone_wav() -> Vec<u8> {
    let rate: u32 = 44_100;
    let frames = rate as usize;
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

fn object(json: serde_json::Value) -> Object {
    serde_json::from_value(json).expect("object")
}

fn image(id: &str, src: &str) -> Object {
    object(serde_json::json!({
        "id": id,
        "kind": { "type": "image", "src": src, "alt": "" },
        "frame": { "x": 0, "y": 0, "w": 100, "h": 100 }
    }))
}

fn audio(id: &str, src: &str) -> Object {
    object(serde_json::json!({
        "id": id,
        "kind": { "type": "audio", "src": src },
        "frame": { "x": 0, "y": 0, "w": 10, "h": 10 }
    }))
}

fn audio_with(id: &str, src: &str, extra: serde_json::Value) -> Object {
    let mut kind = serde_json::json!({ "type": "audio", "src": src });
    kind.as_object_mut()
        .expect("object")
        .extend(extra.as_object().expect("object").clone());
    object(serde_json::json!({
        "id": id,
        "kind": kind,
        "frame": { "x": 0, "y": 0, "w": 10, "h": 10 }
    }))
}

fn video_with(id: &str, src: &str, extra: serde_json::Value) -> Object {
    let mut kind = serde_json::json!({ "type": "video", "src": src });
    kind.as_object_mut()
        .expect("object")
        .extend(extra.as_object().expect("object").clone());
    object(serde_json::json!({
        "id": id,
        "kind": kind,
        "frame": { "x": 0, "y": 0, "w": 10, "h": 10 }
    }))
}

/// Three seconds of 16-bit 44.1 kHz stereo WAV: 300, 500, 700 Hz.
fn ladder_wav() -> Vec<u8> {
    let rate = 44_100u32;
    let mut data = Vec::new();
    for (sec, freq) in [(0u32, 300.0f32), (1, 500.0), (2, 700.0)] {
        let _ = sec;
        for i in 0..rate as usize {
            let t = i as f32 / rate as f32;
            let s = (t * freq * std::f32::consts::TAU).sin() * 12_000.0;
            data.extend_from_slice(&(s as i16).to_le_bytes());
            data.extend_from_slice(&(s as i16).to_le_bytes());
        }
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

fn dominant_hz(pcm: &coursecraft_codecs::Pcm, centre_ms: u64) -> f64 {
    let rate = pcm.sample_rate.max(1);
    let channels = usize::from(pcm.channels.max(1));
    let mono: Vec<f32> = pcm
        .samples
        .chunks_exact(channels)
        .map(|f| f.first().copied().unwrap_or(0.0))
        .collect();
    let from = ((centre_ms.saturating_sub(200)) * u64::from(rate) / 1000) as usize;
    let to = (((centre_ms + 200) * u64::from(rate) / 1000) as usize).min(mono.len());
    let window = mono.get(from..to).unwrap_or(&[]);
    let crossings = window
        .windows(2)
        .filter(|w| w[0] < 0.0 && w[1] >= 0.0)
        .count() as f64;
    crossings / (window.len() as f64 / f64::from(rate))
}

fn resource(id: &str, src: &str) -> coursecraft_course::Resource {
    serde_json::from_value(serde_json::json!({
        "id": id,
        "title": id,
        "target": { "kind": "file", "src": src }
    }))
    .expect("resource")
}

fn with_output(course: &mut Course, q: Option<OutputQuality>) {
    course.editor.last_publish = Some(PublishSettings {
        output: q,
        ..PublishSettings::default()
    });
}

type Media = HashMap<String, Arc<[u8]>>;

fn media_of(files: &[(&str, Vec<u8>)]) -> Media {
    files
        .iter()
        .map(|(name, bytes)| ((*name).to_owned(), Arc::from(bytes.clone())))
        .collect()
}

fn build_with(
    course: &Course,
    media: &Media,
    transcoder: Option<&dyn MediaTranscoder>,
) -> Result<Vec<PackageFile>, PublishError> {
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
    build_package(&input)
}

fn file<'f>(files: &'f [PackageFile], path: &str) -> Option<&'f PackageFile> {
    files.iter().find(|f| f.path == path)
}

fn packaged_course(files: &[PackageFile]) -> Course {
    let json = file(files, "course.json").expect("course.json");
    Course::from_json(std::str::from_utf8(&json.bytes).expect("utf8")).expect("course parses")
}

fn high() -> Option<OutputQuality> {
    Some(OutputQuality::preset(Preset::High))
}

#[test]
fn renamed_sources_never_collide() {
    let mut course = minimal_course("Names");
    let objects = &mut course.scenes[0].slides[0].objects;
    objects.push(image("i1", "pics/a.png"));
    objects.push(image("i2", "pics/a.jpg"));
    objects.push(image("i3", "pics/A-cc.jpg"));
    with_output(&mut course, high());
    let media = media_of(&[
        ("pics/a.png", noisy_png()),
        ("pics/a.jpg", noisy_jpeg(100)),
        ("pics/A-cc.jpg", noisy_jpeg(100)),
    ]);
    let files = build_with(&course, &media, None).expect("builds");
    let mut lower: Vec<String> = files.iter().map(|f| f.path.to_ascii_lowercase()).collect();
    let count = lower.len();
    lower.sort();
    lower.dedup();
    assert_eq!(
        lower.len(),
        count,
        "no two package paths differ only in case"
    );
    // a.jpg and A-cc.jpg are taken (case-insensitively), so the PNG becomes a-cc2.jpg.
    assert!(file(&files, "media/pics/a-cc2.jpg").is_some(), "{lower:?}");
    assert!(file(&files, "media/pics/a.png").is_none());
    assert!(file(&files, "media/pics/a.jpg").is_some());
    let packaged = packaged_course(&files);
    let srcs: Vec<String> = packaged.scenes[0].slides[0]
        .objects
        .iter()
        .filter_map(|o| match &o.kind {
            coursecraft_course::ObjectKind::Image { src, .. } => Some(src.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(srcs, ["pics/a-cc2.jpg", "pics/a.jpg", "pics/A-cc.jpg"]);
}

#[test]
fn resource_shared_with_picture_keeps_bytes() {
    let mut course = minimal_course("Shared");
    course.scenes[0].slides[0]
        .objects
        .push(image("i1", "pic.png"));
    course.resources.push(resource("r1", "pic.png"));
    with_output(&mut course, high());
    let png = noisy_png();
    let media = media_of(&[("pic.png", png.clone())]);
    let files = build_with(&course, &media, None).expect("builds");
    assert_eq!(
        file(&files, "media/pic.png")
            .expect("resource kept")
            .bytes
            .as_ref(),
        png.as_slice(),
        "the download keeps its original bytes"
    );
    let jpg = file(&files, "media/pic.jpg").expect("player copy");
    assert!(jpg.bytes.len() < png.len());
    let packaged = packaged_course(&files);
    assert!(matches!(
        &packaged.resources[0].target,
        coursecraft_course::ResourceTarget::File { src } if src == "pic.png"
    ));
    assert!(matches!(
        &packaged.scenes[0].slides[0].objects[0].kind,
        coursecraft_course::ObjectKind::Image { src, .. } if src == "pic.jpg"
    ));
}

#[test]
fn shared_jpeg_with_resource_gets_a_suffix() {
    let mut course = minimal_course("Shared jpeg");
    course.scenes[0].slides[0]
        .objects
        .push(image("i1", "pic.jpg"));
    course.resources.push(resource("r1", "pic.jpg"));
    with_output(&mut course, high());
    let jpg = noisy_jpeg(100);
    let media = media_of(&[("pic.jpg", jpg.clone())]);
    let files = build_with(&course, &media, None).expect("builds");
    assert_eq!(
        file(&files, "media/pic.jpg").expect("kept").bytes.as_ref(),
        jpg.as_slice()
    );
    assert!(file(&files, "media/pic-cc.jpg").is_some());
}

#[test]
fn course_json_srcs_match_package_files() {
    let mut course = minimal_course("Everything");
    let slide = &mut course.scenes[0].slides[0];
    slide.objects.push(image("i1", "a.png"));
    slide.objects.push(object(serde_json::json!({
        "id": "s1",
        "kind": { "type": "shape", "shape": "rectangle", "fill": "#112233",
                  "fill_style": { "type": "picture", "src": "fill.png" } },
        "frame": { "x": 0, "y": 0, "w": 100, "h": 100 },
        "states": [{ "name": "hover", "src": "state.png" }]
    })));
    slide.objects.push(audio("a1", "voice.wav"));
    course.player.logo = Some("logo.png".into());
    course.background_audio = Some(coursecraft_course::BackgroundAudio {
        src: "music.wav".into(),
        volume: 0.5,
        looping: true,
    });
    course.resources.push(resource("r1", "voice.wav"));
    with_output(&mut course, high());
    let media = media_of(&[
        ("a.png", noisy_png()),
        ("fill.png", noisy_png()),
        ("state.png", noisy_png()),
        ("logo.png", noisy_png()),
        ("voice.wav", tone_wav()),
        ("music.wav", tone_wav()),
    ]);
    let files = build_with(&course, &media, None).expect("builds");
    let packaged = packaged_course(&files);
    let mut checked = 0;
    visit_course_media(&packaged, MediaScope::Publishable, &mut |r| {
        if r.src.is_empty() {
            return;
        }
        let path = format!("media/{}", r.src);
        assert!(file(&files, &path).is_some(), "{path} is not packaged");
        checked += 1;
    });
    assert!(checked >= 7, "{checked}");
    assert!(file(&files, "media/a.jpg").is_some());
    assert!(file(&files, "media/voice.m4a").is_some());
    assert!(file(&files, "media/voice.wav").is_some(), "resource copy");
    assert!(file(&files, "media/music.m4a").is_some());
    assert!(file(&files, "media/music.wav").is_none());
}

#[test]
fn original_preset_is_byte_identical() {
    let mut course = minimal_course("Original");
    course.scenes[0].slides[0]
        .objects
        .push(image("i1", "a.png"));
    course.scenes[0].slides[0]
        .objects
        .push(audio("a1", "voice.wav"));
    let media = media_of(&[("a.png", noisy_png()), ("voice.wav", tone_wav())]);
    let unset = build_with(&course, &media, None).expect("builds");
    // Before output quality, a course without settings shipped every file as it is.
    let json = course.to_json().expect("json");
    assert_eq!(
        file(&unset, "course.json").expect("json").bytes.as_ref(),
        json.as_bytes()
    );
    for (name, bytes) in &media {
        assert_eq!(
            file(&unset, &format!("media/{name}"))
                .expect("packaged")
                .bytes
                .as_ref(),
            bytes.as_ref()
        );
    }
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let original = build_with(&course, &media, None).expect("builds");
    let strip = |files: &[PackageFile]| -> Vec<PackageFile> {
        files
            .iter()
            .filter(|f| f.path != "course.json" && f.path != "imsmanifest.xml")
            .cloned()
            .collect()
    };
    assert_eq!(strip(&unset), strip(&original));
    assert_eq!(
        zip_package(&strip(&unset)).expect("zip"),
        zip_package(&strip(&original)).expect("zip")
    );
}

#[test]
fn undecodable_media_ships_as_is() {
    let mut course = minimal_course("Hostile");
    course.scenes[0].slides[0]
        .objects
        .push(image("i1", "bad.png"));
    course.scenes[0].slides[0]
        .objects
        .push(audio("a1", "bad.wav"));
    with_output(&mut course, high());
    let png = b"\x89PNG\r\n\x1a\n not really".to_vec();
    let wav = b"RIFF\xff\xff\xff\xffWAVEfmt garbage".to_vec();
    let media = media_of(&[("bad.png", png.clone()), ("bad.wav", wav.clone())]);
    let files = build_with(&course, &media, None).expect("builds");
    assert_eq!(
        file(&files, "media/bad.png").expect("kept").bytes.as_ref(),
        png.as_slice()
    );
    assert_eq!(
        file(&files, "media/bad.wav").expect("kept").bytes.as_ref(),
        wav.as_slice()
    );
    let json = course.to_json().expect("json");
    assert_eq!(
        file(&files, "course.json").expect("json").bytes.as_ref(),
        json.as_bytes(),
        "nothing renamed, so course.json is untouched"
    );
}

#[test]
fn larger_result_keeps_original() {
    let mut course = minimal_course("Larger");
    course.scenes[0].slides[0]
        .objects
        .push(image("i1", "small.jpg"));
    let q = OutputQuality {
        preset: Preset::Custom,
        pictures: PictureSettings {
            codec: PictureCodec::Png,
            quality: 100,
            max_side: MaxSide::Original,
        },
        ..OutputQuality::default()
    };
    with_output(&mut course, Some(q));
    let jpg = noisy_jpeg(20);
    let media = media_of(&[("small.jpg", jpg.clone())]);
    let files = build_with(&course, &media, None).expect("builds");
    assert_eq!(
        file(&files, "media/small.jpg")
            .expect("kept")
            .bytes
            .as_ref(),
        jpg.as_slice()
    );
    assert!(file(&files, "media/small.png").is_none());

    // A transcoder that returns a larger file is overruled too.
    struct Bloat;
    impl MediaTranscoder for Bloat {
        fn transcode(&self, job: &TranscodeJob<'_>) -> Result<Option<Encoded>, PublishError> {
            Ok(Some(Encoded {
                bytes: vec![0; job.bytes.len() + 1],
                ext: "png",
            }))
        }
    }
    let files = build_with(&course, &media, Some(&Bloat)).expect("builds");
    assert_eq!(
        file(&files, "media/small.jpg")
            .expect("kept")
            .bytes
            .as_ref(),
        jpg.as_slice()
    );
}

#[test]
fn high_preset_shrinks_wav_to_m4a() {
    let mut course = minimal_course("Audio");
    course.scenes[0].slides[0]
        .objects
        .push(audio("a1", "sounds/voice.wav"));
    with_output(&mut course, high());
    let wav = tone_wav();
    let media = media_of(&[("sounds/voice.wav", wav.clone())]);
    let files = build_with(&course, &media, None).expect("builds");
    let m4a = file(&files, "media/sounds/voice.m4a").expect("m4a");
    assert!(m4a.bytes.len() < wav.len() / 4, "{}", m4a.bytes.len());
    assert!(file(&files, "media/sounds/voice.wav").is_none());
    let packaged = packaged_course(&files);
    assert!(matches!(
        &packaged.scenes[0].slides[0].objects[0].kind,
        coursecraft_course::ObjectKind::Audio { src, .. } if src == "sounds/voice.m4a"
    ));

    // The estimate sees the same saving.
    let resolve = |src: &str| media.get(src).cloned();
    let (orig, est) = estimate_package(&course, &resolve, &OutputQuality::preset(Preset::High));
    assert_eq!(orig, wav.len() as u64);
    assert!(est < orig / 4, "{est} of {orig}");
}

#[test]
fn rewrite_only_touches_media_fields_outside_resources() {
    let json = r#"{"title":"a.png","resources":[{"id":"r","title":"x","target":{"kind":"file","src":"a.png"}}],"fonts":[{"src":"a.png"}],"player":{"logo":"a.png"},"scenes":[{"slides":[{"objects":[{"kind":{"type":"video","src":"v.mp4","poster":"a.png","captions":"a.png"}}]}]}]}"#;
    let map: HashMap<String, String> = [("a.png".to_owned(), "a.jpg".to_owned())].into();
    let out: serde_json::Value =
        serde_json::from_str(&rewrite_media_srcs(json, &map).expect("rewrite")).expect("json");
    assert_eq!(out["title"], "a.png");
    assert_eq!(out["resources"][0]["target"]["src"], "a.png");
    assert_eq!(out["fonts"][0]["src"], "a.png");
    assert_eq!(out["player"]["logo"], "a.jpg");
    let kind = &out["scenes"][0]["slides"][0]["objects"][0]["kind"];
    assert_eq!(kind["poster"], "a.jpg");
    assert_eq!(kind["captions"], "a.png");
    assert_eq!(kind["src"], "v.mp4");
    assert!(matches!(
        rewrite_media_srcs("not json", &map),
        Err(PublishError::CourseJson(_))
    ));
}

#[test]
fn cancelled_publish_is_an_error() {
    let mut course = minimal_course("Cancel");
    course.scenes[0].slides[0]
        .objects
        .push(image("i1", "a.png"));
    with_output(&mut course, high());
    let media = media_of(&[("a.png", noisy_png())]);
    let json = course.to_json().expect("json");
    let resolve = |src: &str| media.get(src).cloned();
    let player = fake_player();
    let cancel = || true;
    let input = PackageInput {
        course: &course,
        course_json: &json,
        player_files: &player,
        media: &resolve,
        transcoder: None,
        progress: None,
        cancel: Some(&cancel),
    };
    assert_eq!(build_package(&input), Err(PublishError::Cancelled));
    let dir = std::env::temp_dir().join(format!("coursecraft-cancel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let out = dir.join("course.zip");
    let result = write_package_file(&input, PackageStandard::Web, &|_| None, &out);
    assert!(matches!(result, Err(PublishError::Cancelled)));
    let left: Vec<_> = std::fs::read_dir(&dir).expect("read").collect();
    assert!(left.is_empty(), "no partial file is left: {left:?}");
    let _ = std::fs::remove_dir_all(&dir);

    // Cancelling half way through a zip.
    let calls = std::cell::Cell::new(0u32);
    let late_cancel = || {
        calls.set(calls.get() + 1);
        calls.get() > 2
    };
    let files = build_with(&course, &media, None).expect("builds");
    let result = zip_package_to_with_progress(
        &files,
        std::io::Cursor::new(Vec::new()),
        &|_| {},
        &late_cancel,
    );
    assert_eq!(result, Err(PublishError::Cancelled));
}

#[test]
fn progress_reports_monotonic_fraction_to_done() {
    let mut course = minimal_course("Progress");
    course.scenes[0].slides[0]
        .objects
        .push(image("i1", "a.png"));
    course.scenes[0].slides[0]
        .objects
        .push(audio("a1", "voice.wav"));
    with_output(&mut course, high());
    let media = media_of(&[("a.png", noisy_png()), ("voice.wav", tone_wav())]);
    let json = course.to_json().expect("json");
    let resolve = |src: &str| media.get(src).cloned();
    let player = fake_player();
    let reports: RefCell<Vec<PublishProgress>> = RefCell::new(Vec::new());
    let progress = |p: &PublishProgress| reports.borrow_mut().push(p.clone());
    let input = PackageInput {
        course: &course,
        course_json: &json,
        player_files: &player,
        media: &resolve,
        transcoder: None,
        progress: Some(&progress),
        cancel: None,
    };
    let mut out = std::io::Cursor::new(Vec::new());
    let files = write_package_to(&input, PackageStandard::Web, &|_| None, &mut out).expect("ok");
    assert!(out.get_ref().starts_with(b"PK"));
    let reports = reports.into_inner();
    let mut last = 0.0f32;
    for r in &reports {
        assert!(r.fraction >= last, "{reports:?}");
        assert!((0.0..=1.0).contains(&r.fraction));
        assert!(r.done_files <= r.total_files || r.total_files == 0, "{r:?}");
        last = r.fraction;
    }
    let done = reports.last().expect("reports");
    assert_eq!(done.phase, PublishPhase::Done);
    assert!((done.fraction - 1.0).abs() < f32::EPSILON);
    assert_eq!(done.total_files, files.len());
    for phase in [
        PublishPhase::Collecting,
        PublishPhase::Transcoding,
        PublishPhase::Writing,
    ] {
        assert!(reports.iter().any(|r| r.phase == phase), "{phase:?}");
    }
    assert!(
        reports
            .iter()
            .any(|r| r.phase == PublishPhase::Transcoding
                && r.current.as_deref() == Some("voice.wav"))
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn cached_transcoder_second_publish_hits_cache() {
    let dir = std::env::temp_dir().join(format!("coursecraft-tcache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut course = minimal_course("Cache");
    course.scenes[0].slides[0]
        .objects
        .push(image("i1", "a.png"));
    course.scenes[0].slides[0]
        .objects
        .push(audio("a1", "voice.wav"));
    course.scenes[0].slides[0]
        .objects
        .push(image("i2", "bad.png"));
    with_output(&mut course, high());
    let media = media_of(&[
        ("a.png", noisy_png()),
        ("voice.wav", tone_wav()),
        ("bad.png", b"garbage".to_vec()),
    ]);
    let cached = CachedTranscoder::new(&dir);
    let first = build_with(&course, &media, Some(&cached)).expect("first");
    assert_eq!((cached.hits(), cached.misses()), (0, 3));
    let second = build_with(&course, &media, Some(&cached)).expect("second");
    assert_eq!(
        (cached.hits(), cached.misses()),
        (3, 3),
        "nothing re-encoded"
    );
    assert_eq!(first, second);
    assert!(file(&second, "media/voice.m4a").is_some());
    // No temporary file is left in the cache.
    for entry in std::fs::read_dir(&dir).expect("cache") {
        let name = entry.expect("entry").file_name();
        assert!(
            !name.to_string_lossy().contains(".tmp-"),
            "{}",
            name.to_string_lossy()
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A job for the cache tests, with an explicit lifetime for the helper.
fn cut_job<'a>(
    bytes: &'a Arc<[u8]>,
    quality: &'a OutputQuality,
    role: MediaRole,
    src: &'a str,
    kept: &'a [(u64, Option<u64>)],
    progress: &'a dyn Fn(f32),
    cancel: &'a dyn Fn() -> bool,
) -> TranscodeJob<'a> {
    TranscodeJob {
        src,
        role,
        bytes,
        quality,
        slide_long_side: 1280,
        progress,
        cancel,
        kept_parts: kept,
        slide_label: "slide 1, 'Slide 1'",
    }
}

#[test]
fn m109_s5_audio_cuts_encode_at_original_quality_through_the_package() {
    let mut course = minimal_course("Cut audio");
    course.scenes[0].slides[0].objects.push(audio_with(
        "a1",
        "sounds/voice.wav",
        serde_json::json!({ "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] }),
    ));
    // "Original" quality: a clip with cuts still encodes (at High).
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let wav = ladder_wav();
    let media = media_of(&[("sounds/voice.wav", wav)]);
    let files = build_with(&course, &media, None).expect("builds");
    let m4a = file(&files, "media/sounds/voice.m4a").expect("encoded without the cut");
    assert!(file(&files, "media/sounds/voice.wav").is_none());
    let pcm = coursecraft_codecs::decode_pcm(&m4a.bytes, Some("m4a")).expect("decodes");
    let ms = pcm.samples.len() as u64 * 1000 / u64::from(pcm.sample_rate) / u64::from(pcm.channels);
    assert!((ms as i64 - 2000).abs() < 80, "{ms} ms");
    assert!(
        (dominant_hz(&pcm, 500) - 300.0).abs() < 60.0,
        "first kept second"
    );
    assert!(
        (dominant_hz(&pcm, 1500) - 700.0).abs() < 60.0,
        "removed second is gone"
    );
}

#[test]
fn m109_s10_video_options_clamp_audio_bitrate_to_aac_ceiling() {
    // The media-check clip: 22050 Hz mono AAC in MP4. The High preset's
    // 160 kbps is above the AAC-LC frame limit for that track
    // (22050 * 6 = 132300 bps), and the encoder refuses it, so a clip
    // with cuts must be offered a bitrate it accepts.
    let bytes: Arc<[u8]> =
        Arc::from(include_bytes!("../../../examples/media-check/media/clip.mp4").as_slice());
    let quality = OutputQuality::preset(Preset::High);
    let kept = [(0u64, Some(19_000u64))];
    let job = cut_job(
        &bytes,
        &quality,
        MediaRole::Video,
        "clip.mp4",
        &kept,
        &|_| {},
        &|| false,
    );
    let opts = crate::cache::video_options(&quality, &job).expect("video options");
    assert!(
        opts.audio_bitrate_bps <= 132_300,
        "bitrate {} must fit the mono 22050 Hz AAC ceiling",
        opts.audio_bitrate_bps
    );
    // Hostile input: unprobeable bytes keep the preset bitrate, and the
    // ceiling helper itself never overflows.
    let junk: Arc<[u8]> = Arc::from(b"not a video".as_slice());
    let job = cut_job(
        &junk,
        &quality,
        MediaRole::Video,
        "clip.mp4",
        &kept,
        &|_| {},
        &|| false,
    );
    let opts = crate::cache::video_options(&quality, &job).expect("video options");
    assert_eq!(opts.audio_bitrate_bps, 160_000);
    assert_eq!(crate::cache::aac_bitrate_ceiling(0, 0), 288_000);
    assert_eq!(
        crate::cache::aac_bitrate_ceiling(u32::MAX, u32::MAX),
        u32::MAX
    );
    assert_eq!(crate::cache::aac_bitrate_ceiling(48_000, 2), 576_000);
}

#[test]
fn m109_s5_trim_only_audio_ships_unchanged_at_original_quality() {
    let mut course = minimal_course("Trim only");
    course.scenes[0].slides[0].objects.push(audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({ "trim": { "start_ms": 500 } }),
    ));
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let wav = ladder_wav();
    let files =
        build_with(&course, &media_of(&[("voice.wav", wav.clone())]), None).expect("builds");
    assert_eq!(
        file(&files, "media/voice.wav")
            .expect("original")
            .bytes
            .as_ref(),
        wav.as_slice(),
        "no cuts, no change"
    );
}

#[test]
fn m109_s5_video_cuts_with_default_transcoder_stop_the_publish_naming_clip_and_slide() {
    let mut course = minimal_course("Cut video");
    course.scenes[0].slides[0].objects.push(video_with(
        "v1",
        "clip.mp4",
        serde_json::json!({ "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] }),
    ));
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let media = media_of(&[("clip.mp4", b"not really a video".to_vec())]);
    let err = build_with(&course, &media, None).expect_err("publish stops");
    assert!(
        matches!(&err, PublishError::CutEncode { src, slide, reason }
            if src == "clip.mp4" && slide.contains("Slide 1") && !reason.is_empty()),
        "{err:?}"
    );
    let message = err.to_string();
    assert!(message.contains("clip.mp4"), "{message}");
    assert!(message.contains("Slide 1"), "{message}");
    assert!(
        message.contains("Remove the cuts from that clip"),
        "{message}"
    );
}

#[test]
fn m109_s5_larger_encoded_result_is_used_for_cuts_only() {
    struct Bigger;
    impl MediaTranscoder for Bigger {
        fn transcode(&self, job: &TranscodeJob<'_>) -> Result<Option<Encoded>, PublishError> {
            Ok(Some(Encoded {
                bytes: vec![7u8; job.bytes.len() + 64],
                ext: "wav",
            }))
        }
    }
    let wav = ladder_wav();
    // With cuts: the larger result is packaged.
    let mut course = minimal_course("Bigger with cuts");
    course.scenes[0].slides[0].objects.push(audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({ "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] }),
    ));
    with_output(&mut course, high());
    let files = build_with(
        &course,
        &media_of(&[("voice.wav", wav.clone())]),
        Some(&Bigger),
    )
    .expect("builds");
    assert_eq!(
        file(&files, "media/voice-cc.wav")
            .expect("larger kept under its own unused name")
            .bytes
            .len(),
        wav.len() + 64
    );
    assert!(
        file(&files, "media/voice.wav").is_none(),
        "the original is not shipped"
    );
    // Without cuts: the original is kept.
    let mut plain = minimal_course("Bigger plain");
    plain.scenes[0].slides[0]
        .objects
        .push(audio("a1", "voice.wav"));
    with_output(&mut plain, high());
    let files = build_with(
        &plain,
        &media_of(&[("voice.wav", wav.clone())]),
        Some(&Bigger),
    )
    .expect("builds");
    assert_eq!(
        file(&files, "media/voice.wav")
            .expect("original kept")
            .bytes
            .as_ref(),
        wav.as_slice()
    );
}

#[test]
fn m109_s5_fake_transcoder_sees_kept_parts_from_the_time_map() {
    struct Recorder(std::sync::Mutex<Vec<Vec<(u64, Option<u64>)>>>);
    impl MediaTranscoder for Recorder {
        fn transcode(&self, job: &TranscodeJob<'_>) -> Result<Option<Encoded>, PublishError> {
            if let Ok(mut seen) = self.0.lock() {
                seen.push(job.kept_parts.to_vec());
            }
            Ok(Some(Encoded {
                bytes: vec![1u8; 16],
                ext: "wav",
            }))
        }
    }
    let seen = Recorder(std::sync::Mutex::new(Vec::new()));
    let mut course = minimal_course("Recorder");
    course.scenes[0].slides[0].objects.push(audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({
            "trim": { "start_ms": 500, "end_ms": 2500 },
            "cuts": [{ "start_ms": 1000, "end_ms": 1500 }]
        }),
    ));
    with_output(&mut course, high());
    let wav = ladder_wav();
    build_with(&course, &media_of(&[("voice.wav", wav)]), Some(&seen)).expect("builds");
    let seen = seen.0.lock().expect("lock").clone();
    assert_eq!(
        seen,
        vec![vec![(500, Some(1000)), (1500, Some(2500))]],
        "{seen:?}"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m109_s5_cached_transcoder_keys_by_cuts_and_never_ships_original_for_cuts() {
    let dir = std::env::temp_dir().join(format!("coursecraft-cuts-{}-cache", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cached = CachedTranscoder::new(&dir);
    let wav = Arc::from(ladder_wav());
    let original = OutputQuality::preset(Preset::Original);
    let noop_progress = |_: f32| {};
    let never_cancel = || false;

    // Audio with cuts encodes even at Original quality.
    let cuts_a: &[(u64, Option<u64>)] = &[(0, Some(1000)), (2000, None)];
    let out = cached
        .transcode(&cut_job(
            &wav,
            &original,
            MediaRole::Audio,
            "voice.wav",
            cuts_a,
            &noop_progress,
            &never_cancel,
        ))
        .expect("audio cuts encode");
    assert!(out.is_some(), "encoded at Original quality");
    let (hits, misses) = (cached.hits(), cached.misses());
    // The same job again is a cache hit.
    let again = cached
        .transcode(&cut_job(
            &wav,
            &original,
            MediaRole::Audio,
            "voice.wav",
            cuts_a,
            &noop_progress,
            &never_cancel,
        ))
        .expect("hit");
    assert_eq!(again, out);
    assert_eq!((cached.hits(), cached.misses()), (hits + 1, misses));
    // Different cuts are a different key: a miss, and a shorter clip.
    let cuts_b: &[(u64, Option<u64>)] = &[(0, Some(500))];
    let out_b = cached
        .transcode(&cut_job(
            &wav,
            &original,
            MediaRole::Audio,
            "voice.wav",
            cuts_b,
            &noop_progress,
            &never_cancel,
        ))
        .expect("other cuts encode");
    assert_eq!(cached.misses(), misses + 1);
    let pcm_b = coursecraft_codecs::decode_pcm(&out_b.expect("some").bytes, Some("m4a")).unwrap();
    let ms_b = pcm_b.samples.len() as u64 * 1000
        / u64::from(pcm_b.sample_rate)
        / u64::from(pcm_b.channels);
    assert!((ms_b as i64 - 500).abs() < 80, "{ms_b} ms");
    // Undecodable audio with cuts is an error, never Ok(None).
    let junk: Arc<[u8]> = Arc::from(b"junk".as_slice());
    let err = cached
        .transcode(&cut_job(
            &junk,
            &original,
            MediaRole::Audio,
            "voice.wav",
            cuts_a,
            &noop_progress,
            &never_cancel,
        ))
        .expect_err("junk with cuts fails");
    assert!(
        matches!(&err, PublishError::CutEncode { src, .. } if src == "voice.wav"),
        "{err:?}"
    );
    // Video with cuts that cannot decode is the same error; without
    // cuts the original still ships (Ok(None)) as before.
    let err = cached
        .transcode(&cut_job(
            &junk,
            &original,
            MediaRole::Video,
            "clip.mp4",
            cuts_a,
            &noop_progress,
            &never_cancel,
        ))
        .expect_err("video with cuts fails");
    assert!(
        matches!(&err, PublishError::CutEncode { src, .. } if src == "clip.mp4"),
        "{err:?}"
    );
    assert_eq!(
        cached
            .transcode(&cut_job(
                &junk,
                &original,
                MediaRole::Video,
                "clip.mp4",
                &[],
                &noop_progress,
                &never_cancel
            ))
            .expect("plain ships original"),
        None
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m109_s5_unwritable_cache_dir_still_encodes_video_cuts_from_a_temp_folder() {
    use coursecraft_video::mp4::{AudioSettings, Mp4Settings, Mp4Writer};
    let base = std::env::temp_dir().join(format!("coursecraft-cuts-{}-temp", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("dir");
    let src_path = base.join("in.mp4");
    let mut writer = Mp4Writer::create(
        &src_path,
        Mp4Settings {
            width: 64,
            height: 48,
            fps: 10,
            audio: Some(AudioSettings {
                sample_rate: 48_000,
                channels: 2,
            }),
            video_bitrate_bps: 500_000,
        },
    )
    .expect("writer");
    for i in 0..20u64 {
        let mut rgba = Vec::with_capacity(64 * 48 * 4);
        for _ in 0..64 * 48 {
            rgba.extend_from_slice(&[200, 30, 30, 255]);
        }
        writer.write_audio(&[0i16; 9600], i * 100).expect("audio");
        writer.write_frame(&rgba, i * 100).expect("frame");
    }
    writer.finish().expect("finish");
    let bytes: Arc<[u8]> = Arc::from(std::fs::read(&src_path).expect("read"));
    // The "cache dir" is a regular file: it cannot be written as a folder.
    let cache_file = base.join("not-a-dir");
    std::fs::write(&cache_file, b"file").expect("cache file");
    let cached = CachedTranscoder::new(&cache_file);
    let quality = OutputQuality::preset(Preset::Original);
    let kept: &[(u64, Option<u64>)] = &[(0, Some(1000))];
    let reports: RefCell<Vec<f32>> = RefCell::new(Vec::new());
    let job = TranscodeJob {
        src: "clip.mp4",
        role: MediaRole::Video,
        bytes: &bytes,
        quality: &quality,
        slide_long_side: 1280,
        progress: &|p| reports.borrow_mut().push(p),
        cancel: &|| false,
        kept_parts: kept,
        slide_label: "slide 1, 'Slide 1'",
    };
    let out = cached.transcode(&job).expect("temp folder encode works");
    let out = out.expect("encoded without the removed second");
    assert_eq!(out.ext, "mp4");
    {
        let seen = reports.borrow();
        assert!(
            seen.iter().any(|&p| p > 0.0 && p < 1.0),
            "progress during the encode: {seen:?}"
        );
        assert_eq!(seen.last(), Some(&1.0));
    }
    // Cancellation still stops a cut encode.
    let noop_progress = |_: f32| {};
    let always_cancel = || true;
    let cancelling = cut_job(
        &bytes,
        &quality,
        MediaRole::Video,
        "clip.mp4",
        kept,
        &noop_progress,
        &always_cancel,
    );
    assert_eq!(cached.transcode(&cancelling), Err(PublishError::Cancelled));
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn m109_s5_failed_cut_publish_leaves_the_previous_package_untouched() {
    let mut course = minimal_course("Failed cut publish");
    course.scenes[0].slides[0].objects.push(video_with(
        "v1",
        "clip.mp4",
        serde_json::json!({ "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] }),
    ));
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let media = media_of(&[("clip.mp4", b"junk".to_vec())]);
    let json = course.to_json().expect("json");
    let resolve = |src: &str| media.get(src).cloned();
    let player = fake_player();
    let input = PackageInput {
        course: &course,
        course_json: &json,
        player_files: &player,
        media: &resolve,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let dir = std::env::temp_dir().join(format!("coursecraft-cut-fail-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("dir");
    let out = dir.join("course.zip");
    std::fs::write(&out, b"previous package").expect("previous");
    let result = write_package_file(&input, PackageStandard::Web, &|_| None, &out);
    assert!(
        matches!(result, Err(PublishError::CutEncode { .. })),
        "{result:?}"
    );
    assert_eq!(
        std::fs::read(&out).expect("previous intact"),
        b"previous package"
    );
    let left: Vec<_> = std::fs::read_dir(&dir).expect("read").collect();
    assert_eq!(left.len(), 1, "no partial file is left: {left:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A fake transcoder whose output names the kept parts it was asked for,
/// so each rendered file can be told apart by its contents.
struct KeptBytes;

impl MediaTranscoder for KeptBytes {
    fn transcode(&self, job: &TranscodeJob<'_>) -> Result<Option<Encoded>, PublishError> {
        let ext = match transcode::kind_of(job.role) {
            Some(transcode::Kind::Video) => "mp4",
            _ => "wav",
        };
        Ok(Some(Encoded {
            bytes: format!("{:?}", job.kept_parts).into_bytes(),
            ext,
        }))
    }
}

fn packaged_audio(packaged: &Course, object_id: &str) -> (String, Option<String>, usize, usize) {
    for slide in packaged.scenes[0].slides.iter() {
        for object in slide
            .objects
            .iter()
            .chain(slide.layers.iter().flat_map(|l| &l.objects))
        {
            if object.id == object_id
                && let coursecraft_course::ObjectKind::Audio {
                    src,
                    captions,
                    cuts,
                    splits,
                    ..
                } = &object.kind
            {
                return (src.clone(), captions.clone(), cuts.len(), splits.len());
            }
        }
    }
    panic!("audio object {object_id} not found in the published course");
}

#[test]
fn m109_s6_two_objects_sharing_a_file_with_different_cuts_get_separate_files_and_no_original() {
    let mut course = minimal_course("Two cuts, one file");
    let slide = &mut course.scenes[0].slides[0];
    slide.objects.push(object(serde_json::json!({
        "id": "a1",
        "kind": { "type": "audio", "src": "voice.wav",
            "trim": { "start_ms": 0 }, "splits": [700],
            "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] },
        "frame": { "x": 0, "y": 0, "w": 10, "h": 10 },
        "timing": { "start_ms": 250, "end_ms": 4000 }
    })));
    slide.objects.push(audio_with(
        "a2",
        "voice.wav",
        serde_json::json!({ "cuts": [{ "start_ms": 0, "end_ms": 1000 }] }),
    ));
    // A third object with the same removed parts as the first shares its file.
    slide.objects.push(audio_with(
        "a3",
        "voice.wav",
        serde_json::json!({ "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] }),
    ));
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let media = media_of(&[("voice.wav", ladder_wav())]);
    let files = build_with(&course, &media, Some(&KeptBytes)).expect("builds");

    assert!(
        file(&files, "media/voice.wav").is_none(),
        "the original must not ship"
    );
    let first = file(&files, "media/voice-cc.wav").expect("first rendered clip");
    let second = file(&files, "media/voice-cc2.wav").expect("second rendered clip");
    assert_eq!(
        first.bytes.as_ref(),
        b"[(0, Some(1000)), (2000, Some(3000))]"
    );
    assert_eq!(second.bytes.as_ref(), b"[(1000, Some(3000))]");

    let packaged = packaged_course(&files);
    let (src1, _, cuts1, splits1) = packaged_audio(&packaged, "a1");
    let (src2, _, cuts2, _) = packaged_audio(&packaged, "a2");
    let (src3, _, _, _) = packaged_audio(&packaged, "a3");
    assert_eq!(src1, "voice-cc.wav");
    assert_eq!(src2, "voice-cc2.wav");
    assert_eq!(
        src3, src1,
        "objects with the same kept parts share the file"
    );
    assert_eq!(
        (cuts1, splits1, cuts2),
        (0, 0, 0),
        "trim, cuts and splits are gone"
    );
    let obj1 = &packaged.scenes[0].slides[0].objects[0];
    assert!(
        matches!(
            obj1.kind,
            coursecraft_course::ObjectKind::Audio { trim: None, .. }
        ),
        "trim is gone from the published object"
    );
    assert_eq!(
        obj1.timing,
        coursecraft_course::Timing {
            start_ms: 250,
            end_ms: Some(4000)
        },
        "timing stays"
    );
}

#[test]
fn m109_s6_original_ships_when_a_plain_clip_resource_and_background_audio_still_need_it() {
    let mut course = minimal_course("Original still needed");
    let slide = &mut course.scenes[0].slides[0];
    slide.objects.push(audio_with(
        "cut",
        "voice.wav",
        serde_json::json!({ "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] }),
    ));
    slide.objects.push(audio("plain", "voice.wav"));
    course.resources.push(resource("r1", "voice.wav"));
    course.background_audio = Some(coursecraft_course::BackgroundAudio {
        src: "voice.wav".into(),
        volume: 1.0,
        looping: false,
    });
    with_output(&mut course, high());
    let wav = ladder_wav();
    let media = media_of(&[("voice.wav", wav.clone())]);
    let files = build_with(&course, &media, Some(&KeptBytes)).expect("builds");

    // The plain copy (kept parts empty in the fake output) and the
    // download and background audio keep the original file itself.
    assert_eq!(
        file(&files, "media/voice.wav")
            .expect("original")
            .bytes
            .as_ref(),
        wav.as_slice()
    );
    assert_eq!(
        file(&files, "media/voice-cc.wav")
            .expect("plain rendered copy")
            .bytes
            .as_ref(),
        b"[]"
    );
    assert!(
        file(&files, "media/voice-cc2.wav")
            .expect("cut copy")
            .bytes
            .as_ref()
            == b"[(0, Some(1000)), (2000, Some(3000))]"
    );
    let packaged = packaged_course(&files);
    let (plain_src, ..) = packaged_audio(&packaged, "plain");
    let (cut_src, ..) = packaged_audio(&packaged, "cut");
    assert_eq!(plain_src, "voice-cc.wav");
    assert_eq!(cut_src, "voice-cc2.wav");
    assert!(matches!(
        &packaged.resources[0].target,
        coursecraft_course::ResourceTarget::File { src } if src == "voice.wav"
    ));
    assert_eq!(
        packaged.background_audio.as_ref().map(|b| b.src.as_str()),
        Some("voice-cc.wav"),
        "background audio plays the plain whole-file copy, as a shared re-encode already did"
    );
}

#[test]
fn m109_s6_published_course_matches_original_in_the_runtime() {
    use coursecraft_course::{Event, Value};
    use coursecraft_logic::{Effect, Input, Player};

    let mut course = minimal_course("Runtime match");
    course.variables = vec![
        coursecraft_course::VariableDef {
            name: "hits".into(),
            value: Value::Number(0.0),
        },
        coursecraft_course::VariableDef {
            name: "ended".into(),
            value: Value::Number(0.0),
        },
    ];
    course.scenes[0].slides[0].duration_ms = 60_000;
    course.scenes[0].slides[0].objects.push(video_with(
        "vid",
        "clip.mp4",
        serde_json::json!({
            "autoplay": true,
            "trim": { "start_ms": 500, "end_ms": 3500 },
            "cuts": [{ "start_ms": 1500, "end_ms": 2500 }],
            "cues": [
                { "id": "before", "at_ms": 1000.0, "name": "Before" },
                { "id": "in_cut", "at_ms": 2000.0, "name": "In Cut" },
                { "id": "at_end", "at_ms": 2500.0, "name": "At Cut End" },
                { "id": "after", "at_ms": 3000.0, "name": "After" },
                { "id": "at_trim_end", "at_ms": 3500.0, "name": "At Trim End" }
            ]
        }),
    ));
    for cue in ["before", "in_cut", "at_end", "after", "at_trim_end"] {
        course.scenes[0].slides[0].triggers.push(
            serde_json::from_value(serde_json::json!({
                "when": { "event": "cue_reached", "object": "vid", "cue": cue },
                "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 }
            }))
            .expect("trigger"),
        );
    }
    course.scenes[0].slides[0].triggers.push(
        serde_json::from_value(serde_json::json!({
            "when": { "event": "media_ends", "object": "vid" },
            "action": { "action": "set_variable", "variable": "ended", "op": "add", "value": 1 }
        }))
        .expect("trigger"),
    );
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let media = media_of(&[("clip.mp4", b"not really a video".to_vec())]);
    let files = build_with(&course, &media, Some(&KeptBytes)).expect("builds");
    assert!(
        file(&files, "media/clip.mp4").is_none(),
        "the original must not ship"
    );
    assert!(
        file(&files, "media/clip-cc.mp4").is_some(),
        "the rendered clip ships"
    );

    let packaged = packaged_course(&files);
    let video = packaged.scenes[0].slides[0]
        .objects
        .iter()
        .find_map(|o| match &o.kind {
            coursecraft_course::ObjectKind::Video {
                src,
                trim,
                cuts,
                cues,
                ..
            } => Some((src.clone(), *trim, cuts.clone(), cues.clone())),
            _ => None,
        })
        .expect("published video");
    assert_eq!(video.0, "clip-cc.mp4");
    assert_eq!(
        video.1,
        Some(coursecraft_course::Trim {
            start_ms: 0,
            end_ms: Some(2000)
        }),
        "a rendered video with cues keeps a trim to its rendered length"
    );
    assert!(video.2.is_empty(), "cuts are gone");
    let cue_times: Vec<(&str, f64)> = video.3.iter().map(|c| (c.id.as_str(), c.at_ms)).collect();
    assert_eq!(
        cue_times,
        [
            ("before", 500.0),
            ("at_end", 1000.0),
            ("after", 1500.0),
            ("at_trim_end", 2000.0)
        ],
        "cues in removed parts are left out, the rest move to clip time"
    );
    let trigger_cues: Vec<&str> = packaged.scenes[0].slides[0]
        .triggers
        .iter()
        .filter_map(|t| match &t.when {
            Event::CueReached { cue, .. } => Some(cue.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        trigger_cues,
        ["before", "at_end", "after", "at_trim_end"],
        "the trigger for the removed cue goes with it"
    );
    assert!(
        !packaged
            .validate()
            .iter()
            .any(|i| i.severity == coursecraft_course::Severity::Error),
        "the published course validates: {:?}",
        packaged.validate()
    );

    // The same inputs, next to each other in the runtime: file times for
    // the original, clip times for the published course.
    let cue_ids = |fx: &[Effect]| -> Vec<String> {
        fx.iter()
            .filter_map(|e| match e {
                Effect::CueReached { cue, .. } => Some(cue.clone()),
                _ => None,
            })
            .collect()
    };
    let mut original_player = Player::new(&course).expect("original player");
    original_player.handle(&Input::Start);
    let mut original_cues = Vec::new();
    for at_ms in [600.0, 1600.0, 2600.0, 3100.0] {
        original_cues.extend(cue_ids(&original_player.handle(&Input::MediaTime {
            object: "vid".into(),
            at_ms,
        })));
    }
    let mut published_player = Player::new(&packaged).expect("published player");
    published_player.handle(&Input::Start);
    let mut published_cues = Vec::new();
    for at_ms in [100.0, 1100.0, 1600.0] {
        published_cues.extend(cue_ids(&published_player.handle(&Input::MediaTime {
            object: "vid".into(),
            at_ms,
        })));
    }
    assert_eq!(original_cues, ["before", "at_end", "after"]);
    assert_eq!(published_cues, original_cues, "the same cues fire in both");
    assert_eq!(
        published_player.state().variables.get("hits"),
        original_player.state().variables.get("hits")
    );
    // The end of the clip: the original ends at its trim end, the
    // published clip at its file end; each fires media-ends once.
    original_player.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 3500.0,
    });
    published_player.handle(&Input::MediaEnded {
        object: "vid".into(),
    });
    assert_eq!(
        published_player.state().variables.get("ended"),
        Some(&Value::Number(1.0))
    );
    assert_eq!(
        published_player.state().variables.get("ended"),
        original_player.state().variables.get("ended")
    );
}

#[test]
fn m109_s6_captions_are_converted_per_kept_parts_and_shortened_at_cuts() {
    let vtt = "WEBVTT - lesson\n\nSTYLE\n::cue { color: lime }\n\ncue-1\n\
               00:00.500 --> 00:01.500 align:center line:90%\nHello one\n\n\
               00:01.200 --> 00:02.800\nSpans the cut\n\n\
               00:01.500 --> 00:01.900\nWholly inside\n\n\
               00:02.500 --> 00:03.000\nAfter\n";
    let mut course = minimal_course("Captions with cuts");
    let slide = &mut course.scenes[0].slides[0];
    slide.objects.push(audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({
            "captions": "cap.vtt",
            "cuts": [{ "start_ms": 1000, "end_ms": 2000 }]
        }),
    ));
    slide.objects.push(audio_with(
        "a2",
        "voice.wav",
        serde_json::json!({
            "captions": "cap.vtt",
            "cuts": [{ "start_ms": 0, "end_ms": 1500 }]
        }),
    ));
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let media = media_of(&[
        ("voice.wav", ladder_wav()),
        ("cap.vtt", vtt.as_bytes().to_vec()),
    ]);
    let files = build_with(&course, &media, Some(&KeptBytes)).expect("builds");
    assert!(
        file(&files, "media/cap.vtt").is_none(),
        "the original captions do not ship"
    );

    let packaged = packaged_course(&files);
    let (_, cap1, ..) = packaged_audio(&packaged, "a1");
    let (_, cap2, ..) = packaged_audio(&packaged, "a2");
    let cap1 = cap1.expect("a1 captions");
    let cap2 = cap2.expect("a2 captions");
    assert_ne!(
        cap1, cap2,
        "different kept parts get different caption files"
    );
    let text1 = String::from_utf8(
        file(&files, &format!("media/{cap1}"))
            .expect("a1 caption file")
            .bytes
            .to_vec(),
    )
    .expect("utf8");
    let text2 = String::from_utf8(
        file(&files, &format!("media/{cap2}"))
            .expect("a2 caption file")
            .bytes
            .to_vec(),
    )
    .expect("utf8");
    // a1 removes [1000, 2000): the first cue shortens to the cut, the
    // spanning cue joins across it, the wholly-inside cue is left out.
    assert!(
        text1.contains("cue-1\n00:00.500 --> 00:01.000 align:center line:90%"),
        "{text1}"
    );
    assert!(
        text1.contains("00:01.000 --> 00:01.800\nSpans the cut"),
        "{text1}"
    );
    assert!(text1.contains("00:01.500 --> 00:02.000\nAfter"), "{text1}");
    assert!(!text1.contains("Wholly inside"), "{text1}");
    assert!(
        text1.contains("::cue { color: lime }"),
        "styles stay: {text1}"
    );
    assert!(text1.contains("Hello one"), "text stays: {text1}");
    // a2 removes [0, 1500): the first two cues are gone or start at 0.
    assert!(!text2.contains("Hello one"), "{text2}");
    assert!(
        text2.contains("00:00.000 --> 00:01.300\nSpans the cut"),
        "{text2}"
    );
    assert!(text2.contains("00:01.000 --> 00:01.500\nAfter"), "{text2}");
    // The cue inside the first clip's removed part is kept here: this
    // clip removes the head of the file, not that span.
    assert!(
        text2.contains("00:00.000 --> 00:00.400\nWholly inside"),
        "{text2}"
    );
}

#[test]
fn m109_s6_manifest_and_every_standard_carry_the_rendered_file_not_the_original() {
    let mut course = minimal_course("Standards");
    course.scenes[0].slides[0].objects.push(audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({ "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] }),
    ));
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let media = media_of(&[("voice.wav", ladder_wav())]);
    let json = course.to_json().expect("json");
    let resolve = |src: &str| media.get(src).cloned();
    let player = fake_player();
    let standards = [
        PackageStandard::Web,
        PackageStandard::Scorm(Standard::Scorm12),
        PackageStandard::Scorm(Standard::Scorm2004),
        PackageStandard::Xapi(coursecraft_xapi::Flavor::Xapi),
        PackageStandard::Xapi(coursecraft_xapi::Flavor::Cmi5),
        PackageStandard::Lti,
    ];
    for standard in standards {
        let input = PackageInput {
            course: &course,
            course_json: &json,
            player_files: &player,
            media: &resolve,
            transcoder: Some(&KeptBytes),
            progress: None,
            cancel: None,
        };
        let files = build_package_standard_with_folders(&input, standard, &|_| None)
            .expect("package builds");
        assert!(file(&files, "media/voice-cc.wav").is_some(), "{standard:?}");
        assert!(file(&files, "media/voice.wav").is_none(), "{standard:?}");
        if let Some(manifest) = file(&files, "imsmanifest.xml") {
            let text = String::from_utf8_lossy(&manifest.bytes);
            assert!(text.contains("media/voice-cc.wav"), "{standard:?}: {text}");
            assert!(!text.contains("media/voice.wav"), "{standard:?}: {text}");
        }
        let packaged = packaged_course(&files);
        let (src, ..) = packaged_audio(&packaged, "a1");
        assert_eq!(src, "voice-cc.wav", "{standard:?}");
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m109_s6_second_publish_reuses_the_cache_for_rendered_clips() {
    let dir = std::env::temp_dir().join(format!("coursecraft-s6-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut course = minimal_course("Cache reuse");
    course.scenes[0].slides[0].objects.push(audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({ "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] }),
    ));
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let media = media_of(&[("voice.wav", ladder_wav())]);
    let cached = CachedTranscoder::new(&dir);
    let first = build_with(&course, &media, Some(&cached)).expect("first publish");
    let (hits1, misses1) = (cached.hits(), cached.misses());
    assert!(misses1 >= 1, "the cut clip was encoded");
    let second = build_with(&course, &media, Some(&cached)).expect("second publish");
    assert_eq!(cached.misses(), misses1, "nothing is re-encoded");
    assert!(cached.hits() > hits1, "the second publish hits the cache");
    assert_eq!(first, second, "both packages are identical");
    assert!(file(&second, "media/voice.m4a").is_some());
    assert!(file(&second, "media/voice.wav").is_none());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m109_s6_estimate_counts_cut_clips_at_original_quality() {
    let wav = ladder_wav();
    let media = media_of(&[("voice.wav", wav.clone())]);
    let resolve = |src: &str| media.get(src).cloned();
    let original_q = OutputQuality::preset(Preset::Original);

    let mut one = minimal_course("Estimate one");
    one.scenes[0].slides[0].objects.push(audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({ "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] }),
    ));
    let (orig, est) = estimate_package(&one, &resolve, &original_q);
    assert_eq!(orig, wav.len() as u64);
    assert!(
        est < orig / 2,
        "a clip with a removed third estimates below the original even at Original: {est} of {orig}"
    );

    let mut two = minimal_course("Estimate two");
    two.scenes[0].slides[0].objects.push(audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({ "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] }),
    ));
    two.scenes[0].slides[0].objects.push(audio_with(
        "a2",
        "voice.wav",
        serde_json::json!({ "cuts": [{ "start_ms": 0, "end_ms": 1500 }] }),
    ));
    let (_, est_two) = estimate_package(&two, &resolve, &original_q);
    assert!(
        est_two > est,
        "each distinct rendered clip counts: {est_two} with two sets of cuts, {est} with one"
    );
}

#[test]
fn m109_s6_hostile_cuts_convert_safely_in_the_published_course() {
    let recorded: std::sync::Mutex<Vec<Vec<(u64, Option<u64>)>>> =
        std::sync::Mutex::new(Vec::new());
    struct Recorder<'a>(&'a std::sync::Mutex<Vec<Vec<(u64, Option<u64>)>>>);
    impl MediaTranscoder for Recorder<'_> {
        fn transcode(&self, job: &TranscodeJob<'_>) -> Result<Option<Encoded>, PublishError> {
            if let Ok(mut seen) = self.0.lock() {
                seen.push(job.kept_parts.to_vec());
            }
            Ok(Some(Encoded {
                bytes: vec![3u8; 8],
                ext: match transcode::kind_of(job.role) {
                    Some(transcode::Kind::Video) => "mp4",
                    _ => "wav",
                },
            }))
        }
    }
    let mut course = minimal_course("Hostile cuts");
    course.scenes[0].slides[0].objects.push(audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({
            "trim": { "start_ms": 500 },
            "cuts": [
                { "start_ms": 2500, "end_ms": 999_999 },
                { "start_ms": 1000, "end_ms": 1500 },
                { "start_ms": 1200, "end_ms": 2000 },
                { "start_ms": 2000, "end_ms": 1000 },
                { "start_ms": 0, "end_ms": 0 },
                { "start_ms": 0, "end_ms": 18446744073709551615u64 }
            ]
        }),
    ));
    course.scenes[0].slides[0].objects.push(video_with(
        "v1",
        "clip.mp4",
        serde_json::json!({
            "trim": { "start_ms": 500, "end_ms": 3500 },
            "cuts": [{ "start_ms": 1000, "end_ms": 2000 }],
            "cues": [
                { "id": "huge", "at_ms": 1e30, "name": "Huge" },
                { "id": "gone", "at_ms": 1500.0, "name": "Gone" },
                { "id": "ok", "at_ms": 2200.0, "name": "Ok" }
            ]
        }),
    ));
    for cue in ["huge", "gone", "ok"] {
        course.scenes[0].slides[0].triggers.push(
            serde_json::from_value(serde_json::json!({
                "when": { "event": "cue_reached", "object": "v1", "cue": cue },
                "action": { "action": "set_variable", "variable": "x", "value": 1 }
            }))
            .expect("trigger"),
        );
    }
    course.variables.push(coursecraft_course::VariableDef {
        name: "x".into(),
        value: coursecraft_course::Value::Number(0.0),
    });
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let media = media_of(&[("voice.wav", ladder_wav()), ("clip.mp4", b"junk".to_vec())]);
    // The whole-file cut on the audio leaves nothing to keep after the
    // earlier cuts are merged over the trim window... it covers the
    // window, so publishing must stop naming the clip instead.
    let recorder = Recorder(&recorded);
    let err = build_with(&course, &media, Some(&recorder)).expect_err("nothing kept stops");
    assert!(
        matches!(&err, PublishError::CutEncode { src, .. } if src == "voice.wav"),
        "{err:?}"
    );

    // Without the whole-file cut the hostile remainder converts cleanly.
    course.scenes[0].slides[0].objects[0] = audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({
            "trim": { "start_ms": 500 },
            "cuts": [
                { "start_ms": 2500, "end_ms": 999_999 },
                { "start_ms": 1000, "end_ms": 1500 },
                { "start_ms": 1200, "end_ms": 2000 },
                { "start_ms": 2000, "end_ms": 1000 },
                { "start_ms": 0, "end_ms": 0 }
            ]
        }),
    );
    let files = build_with(&course, &media, Some(&recorder)).expect("builds");
    let seen = recorded.lock().expect("lock").clone();
    assert!(
        seen.iter()
            .any(|kept| kept == &[(500, Some(1000)), (2000, Some(2500))]),
        "unsorted, overlapping and past-the-end cuts merge and clamp: {seen:?}"
    );
    let packaged = packaged_course(&files);
    assert!(
        !packaged
            .validate()
            .iter()
            .any(|i| i.severity == coursecraft_course::Severity::Error),
        "the published course validates: {:?}",
        packaged.validate()
    );
    let video = packaged.scenes[0].slides[0]
        .objects
        .iter()
        .find_map(|o| match &o.kind {
            coursecraft_course::ObjectKind::Video { cues, .. } => Some(cues.clone()),
            _ => None,
        })
        .expect("published video");
    assert_eq!(video.len(), 1, "hostile and removed cues are left out");
    assert_eq!(video[0].id, "ok");
    assert_eq!(video[0].at_ms, 700.0);
}

#[test]
fn m109_s6_cuts_on_layers_masters_and_bank_slides_render_too() {
    let audio = |id: &str, src: &str| -> serde_json::Value {
        serde_json::json!({
            "id": id,
            "kind": { "type": "audio", "src": src,
                "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] },
            "frame": { "x": 0, "y": 0, "w": 10, "h": 10 }
        })
    };
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1, "id": "containers", "title": "Containers",
            "slide_size": { "w": 400, "h": 300 },
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                "id": "s1", "title": "Slide", "duration_ms": 5000,
                "master": "m1",
                "objects": [],
                "layers": [{ "id": "l1", "name": "Layer", "objects": [audio("lay", "layer.wav")] }]
            }]}],
            "masters": [{
                "id": "m1", "title": "Master", "duration_ms": 5000,
                "objects": [audio("mast", "master.wav")]
            }],
            "banks": [{
                "id": "b1", "title": "Bank",
                "slides": [{
                    "id": "bs1", "title": "Bank Slide", "duration_ms": 5000,
                    "objects": [audio("bank", "bank.wav")]
                }]
            }]
        })
        .to_string(),
    )
    .expect("course parses");
    let wav = ladder_wav();
    let media = media_of(&[
        ("layer.wav", wav.clone()),
        ("master.wav", wav.clone()),
        ("bank.wav", wav),
    ]);
    let files = build_with(&course, &media, Some(&KeptBytes)).expect("builds");
    for stem in ["layer", "master", "bank"] {
        assert!(
            file(&files, &format!("media/{stem}-cc.wav")).is_some(),
            "{stem} rendered"
        );
        assert!(
            file(&files, &format!("media/{stem}.wav")).is_none(),
            "{stem} original gone"
        );
    }
    let packaged = packaged_course(&files);
    let layer_src = &packaged.scenes[0].slides[0].layers[0].objects[0].kind;
    assert!(
        matches!(layer_src, coursecraft_course::ObjectKind::Audio { src, .. } if src == "layer-cc.wav")
    );
    let master_src = &packaged.masters[0].objects[0].kind;
    assert!(
        matches!(master_src, coursecraft_course::ObjectKind::Audio { src, .. } if src == "master-cc.wav")
    );
    let bank_src = &packaged.banks[0].slides[0].objects[0].kind;
    assert!(
        matches!(bank_src, coursecraft_course::ObjectKind::Audio { src, .. } if src == "bank-cc.wav")
    );
}

#[test]
fn rename_inside_web_folder_terminates_and_ships_original() {
    // Every candidate refused: a bounded search that gives up.
    assert_eq!(transcode::unique_name("a/b.png", "jpg", |_| false), None);
    let mut tries = 0;
    let _ = transcode::unique_name("b.png", "jpg", |_| {
        tries += 1;
        false
    });
    assert_eq!(tries, transcode::MAX_RENAME_ATTEMPTS);

    // A picture inside a web object's folder is never re-encoded or renamed.
    let mut course = minimal_course("Web");
    let slide = &mut course.scenes[0].slides[0];
    slide.objects.push(object(serde_json::json!({
        "id": "w1",
        "kind": {
            "type": "web",
            "source": { "type": "folder", "path": "web/site", "entry": "index.html" }
        },
        "frame": { "x": 0, "y": 0, "w": 100, "h": 100 }
    })));
    slide.objects.push(image("i1", "web/site/pic.png"));
    with_output(&mut course, high());
    let png = noisy_png();
    let media = media_of(&[("web/site/pic.png", png.clone())]);
    let json = course.to_json().expect("json");
    let resolve = |src: &str| media.get(src).cloned();
    let player = fake_player();
    let input = PackageInput {
        course: &course,
        course_json: &json,
        player_files: &player,
        media: &resolve,
        transcoder: None,
        progress: None,
        cancel: None,
    };
    let folder = |path: &str| {
        (path == "web/site").then(|| {
            vec![(
                "web/site/index.html".to_owned(),
                Arc::from(b"<html></html>".as_slice()),
            )]
        })
    };
    let files =
        build_package_standard_with_folders(&input, PackageStandard::Web, &folder).expect("builds");
    assert_eq!(
        file(&files, "media/web/site/pic.png")
            .expect("original")
            .bytes
            .as_ref(),
        png.as_slice()
    );
    assert!(!files.iter().any(|f| f.path.ends_with(".jpg")));
    assert_eq!(
        file(&files, "course.json").expect("json").bytes.as_ref(),
        json.as_bytes()
    );
}

#[test]
fn m109_s6_cut_audio_shared_with_resource_ships_no_orphan_and_estimates_without_triple_count() {
    let mut course = minimal_course("Cut plus resource");
    course.scenes[0].slides[0].objects.push(audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({
            "cuts": [{ "start_ms": 1000, "end_ms": 2000 }],
            "compression": "standard"
        }),
    ));
    course.resources.push(resource("r1", "voice.wav"));
    let standard_q = OutputQuality::preset(Preset::Standard);
    with_output(&mut course, Some(standard_q));

    let wav = ladder_wav();
    let media = media_of(&[("voice.wav", wav.clone())]);
    let files = build_with(&course, &media, None).expect("builds");

    let media_paths: Vec<&str> = files
        .iter()
        .filter(|f| f.path.starts_with("media/"))
        .map(|f| f.path.as_str())
        .collect();
    // Exactly two media files: the original WAV for the Resource download
    // and the single cut M4A for the audio object — no orphaned uncut M4A.
    assert_eq!(media_paths.len(), 2, "media paths: {media_paths:?}");
    assert!(media_paths.contains(&"media/voice.wav"), "{media_paths:?}");
    let cut_path = media_paths
        .iter()
        .copied()
        .find(|&p| p != "media/voice.wav")
        .expect("cut m4a");
    assert!(cut_path.ends_with(".m4a"), "{cut_path}");
    assert_eq!(
        file(&files, "media/voice.wav")
            .expect("resource wav")
            .bytes
            .as_ref(),
        wav.as_slice(),
        "resource keeps original bytes"
    );

    // Every packaged media file is referenced by the published course, and
    // imsmanifest.xml lists only those two media files.
    let packaged = packaged_course(&files);
    let mut referenced = std::collections::HashSet::new();
    visit_course_media(&packaged, MediaScope::Publishable, &mut |r| {
        referenced.insert(format!("media/{}", r.src));
    });
    for path in &media_paths {
        assert!(
            referenced.contains(*path),
            "unreferenced media file {path} in package; referenced: {referenced:?}"
        );
    }
    let manifest = std::str::from_utf8(&file(&files, "imsmanifest.xml").expect("manifest").bytes)
        .expect("utf8");
    assert!(manifest.contains("media/voice.wav"), "{manifest}");
    assert!(manifest.contains(cut_path), "{manifest}");
    assert_eq!(
        manifest.matches(".m4a").count(),
        1,
        "manifest must list only one m4a: {manifest}"
    );

    // estimate_package equals cut_variant + resource (no triple-counting).
    let mut cut_only = minimal_course("Cut only");
    cut_only.scenes[0].slides[0].objects.push(audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({
            "cuts": [{ "start_ms": 1000, "end_ms": 2000 }],
            "compression": "standard"
        }),
    ));
    with_output(&mut cut_only, Some(standard_q));
    let resolve = |src: &str| media.get(src).cloned();
    let (cut_orig, cut_est) = estimate_package(&cut_only, &resolve, &standard_q);
    let (both_orig, both_est) = estimate_package(&course, &resolve, &standard_q);
    assert_eq!(both_orig, cut_orig + wav.len() as u64);
    assert_eq!(both_est, cut_est + wav.len() as u64);

    // Also verify a cut clip does not pollute a shared plain clip's quality
    // or force a plain transcode at Original.
    let mut shared_plain = minimal_course("Cut plus plain");
    shared_plain.scenes[0].slides[0].objects.push(audio_with(
        "a_cut",
        "voice.wav",
        serde_json::json!({
            "cuts": [{ "start_ms": 1000, "end_ms": 2000 }],
            "compression": "high"
        }),
    ));
    shared_plain.scenes[0].slides[0]
        .objects
        .push(audio("a_plain", "voice.wav"));
    with_output(
        &mut shared_plain,
        Some(OutputQuality::preset(Preset::Original)),
    );
    let plain_jobs: std::sync::Mutex<Vec<Vec<(u64, Option<u64>)>>> =
        std::sync::Mutex::new(Vec::new());
    struct Spy<'a>(&'a std::sync::Mutex<Vec<Vec<(u64, Option<u64>)>>>);
    impl MediaTranscoder for Spy<'_> {
        fn transcode(&self, job: &TranscodeJob<'_>) -> Result<Option<Encoded>, PublishError> {
            self.0.lock().expect("lock").push(job.kept_parts.to_vec());
            DefaultTranscoder.transcode(job)
        }
    }
    let spy = Spy(&plain_jobs);
    let files = build_with(&shared_plain, &media, Some(&spy)).expect("builds");
    let seen = plain_jobs.lock().expect("lock");
    assert_eq!(
        seen.len(),
        1,
        "plain copy at Original must not run transcoder: {seen:?}"
    );
    assert!(!seen[0].is_empty(), "only the cut variant transcoded");
    let pkg = packaged_course(&files);
    let plain_src = match &pkg.scenes[0].slides[0].objects[1].kind {
        coursecraft_course::ObjectKind::Audio { src, .. } => src.clone(),
        other => panic!("expected audio: {other:?}"),
    };
    assert_eq!(plain_src, "voice.wav");
}

#[test]
fn m109_s6_fractional_cues_before_start_snap_to_zero_and_past_end_are_dropped() {
    let mut course = minimal_course("Fractional cues");
    course.scenes[0].slides[0].objects.push(video_with(
        "v1",
        "clip.mp4",
        serde_json::json!({
            "trim": { "start_ms": 1000, "end_ms": 3000 },
            "cuts": [{ "start_ms": 1500, "end_ms": 2000 }],
            "cues": [
                { "id": "before", "at_ms": 500.5, "name": "Before" },
                { "id": "start", "at_ms": 1000.0, "name": "Start" },
                { "id": "end", "at_ms": 3000.0, "name": "End" },
                { "id": "past", "at_ms": 3000.7, "name": "Past" }
            ]
        }),
    ));
    for cue in ["before", "start", "end", "past"] {
        course.scenes[0].slides[0].triggers.push(
            serde_json::from_value(serde_json::json!({
                "when": { "event": "cue_reached", "object": "v1", "cue": cue },
                "action": { "action": "set_variable", "variable": "x", "value": 1 }
            }))
            .expect("trigger"),
        );
    }
    course.variables.push(coursecraft_course::VariableDef {
        name: "x".into(),
        value: coursecraft_course::Value::Number(0.0),
    });
    let media = media_of(&[("clip.mp4", b"video".to_vec())]);
    let files = build_with(&course, &media, Some(&KeptBytes)).expect("builds");
    let packaged = packaged_course(&files);
    assert!(
        !packaged
            .validate()
            .iter()
            .any(|i| i.severity == coursecraft_course::Severity::Error),
        "published course must validate: {:?}",
        packaged.validate()
    );
    let cues = match &packaged.scenes[0].slides[0].objects[0].kind {
        coursecraft_course::ObjectKind::Video { cues, .. } => cues.clone(),
        other => panic!("expected video: {other:?}"),
    };
    let pairs: Vec<(&str, f64)> = cues.iter().map(|c| (c.id.as_str(), c.at_ms)).collect();
    assert_eq!(
        pairs,
        vec![("before", 0.0), ("start", 0.0), ("end", 1500.0)],
        "cue order and boundary conversion must match runtime"
    );
    let trigger_cues: Vec<&str> = packaged.scenes[0].slides[0]
        .triggers
        .iter()
        .filter_map(|t| match &t.when {
            coursecraft_course::Event::CueReached { cue, .. } => Some(cue.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(trigger_cues, vec!["before", "start", "end"]);
}

#[test]
fn m109_s6_master_placeholder_splits_vtt_whitespace_lines_and_silent_webm_probe() {
    // (a) A course whose only `splits` are on a master video placeholder
    // must strip `splits` from published `course.json`.
    let course = Course::from_json(
        &serde_json::json!({
            "schema_version": 1, "id": "ph-splits", "title": "Placeholder Splits",
            "slide_size": { "w": 400, "h": 300 },
            "scenes": [{ "id": "sc", "title": "Scene", "slides": [{
                "id": "s1", "title": "Slide", "duration_ms": 5000, "master": "m1",
                "objects": []
            }]}],
            "masters": [{
                "id": "m1", "title": "Master", "duration_ms": 5000,
                "objects": [{
                    "id": "ph1",
                    "placeholder": "media",
                    "kind": { "type": "video", "src": "clip.mp4", "splits": [1000, 2000] },
                    "frame": { "x": 0, "y": 0, "w": 200, "h": 150 }
                }]
            }]
        })
        .to_string(),
    )
    .expect("course parses");
    let media = media_of(&[("clip.mp4", b"video".to_vec())]);
    let files = build_with(&course, &media, None).expect("builds");
    let packaged = packaged_course(&files);
    match &packaged.masters[0].objects[0].kind {
        coursecraft_course::ObjectKind::Video { splits, .. } => {
            assert!(splits.is_empty(), "placeholder splits leaked: {splits:?}");
        }
        other => panic!("expected video placeholder: {other:?}"),
    }

    // (b) the shared caption retiming moves cues separated by a whitespace-only blank line.
    let map = coursecraft_course::ClipMap::new(
        None,
        &[coursecraft_course::MediaCut {
            start_ms: 1000,
            end_ms: 2000,
        }],
        Some(4000),
    );
    let vtt = b"WEBVTT\n\n00:00:00.200 --> 00:00:00.800\nFirst\n   \n00:00:02.200 --> 00:00:02.800\nSecond\n";
    let converted = String::from_utf8(coursecraft_course::retime_webvtt(vtt, &map)).expect("utf8");
    assert!(
        converted.contains("00:00:00.200 --> 00:00:00.800\nFirst"),
        "{converted}"
    );
    assert!(
        converted.contains("00:00:01.200 --> 00:00:01.800\nSecond"),
        "second cue after whitespace-only line was not retimed: {converted}"
    );

    // (c) Silent WebM duration and dimensions probe from Matroska headers,
    // so a trailing cut [2000, 4000) closes the ClipMap and drops captions
    // and cues at/after the file end.
    use craft_audio::craft_media::matroska::{MkvWriter, MuxOptions, TrackKind, TrackSpec};
    let mut track = TrackSpec::new(TrackKind::Video, "V_VP9");
    track.video_size = Some((320, 180));
    track.default_duration_ns = Some(1_000_000_000);
    let opts = MuxOptions {
        doc_type: "webm".into(),
        ..MuxOptions::default()
    };
    let mut writer =
        MkvWriter::new(std::io::Cursor::new(Vec::new()), vec![track], opts).expect("mkv writer");
    for sec in 0..4i64 {
        writer
            .write_frame(
                0,
                sec * 1_000_000_000,
                true,
                &[0x82, 0x49, 0x83, 0x42],
                Some(1_000_000_000),
            )
            .expect("write frame");
    }
    let webm = writer.finish().expect("finish webm").into_inner();
    let (secs, pixels) = transcode::video_probe(&webm);
    assert_eq!(pixels, Some((320, 180)));
    assert!(
        secs.is_some_and(|s| (s - 4.0).abs() < 0.05),
        "expected ~4.0 s from silent webm, got {secs:?}"
    );

    let mut webm_course = minimal_course("Silent WebM trailing cut");
    webm_course.scenes[0].slides[0].objects.push(video_with(
        "v1",
        "silent.webm",
        serde_json::json!({
            "cuts": [{ "start_ms": 2000, "end_ms": 4000 }],
            "captions": "caps.vtt",
            "cues": [
                { "id": "kept", "at_ms": 1000.0, "name": "Kept" },
                { "id": "at_end", "at_ms": 4000.0, "name": "AtEnd" },
                { "id": "after", "at_ms": 4500.0, "name": "After" }
            ]
        }),
    ));
    let webm_vtt = b"WEBVTT\n\n00:00:00.500 --> 00:00:01.000\nKept\n\n00:00:04.200 --> 00:00:04.800\nAfterEnd\n";
    let webm_media = media_of(&[("silent.webm", webm), ("caps.vtt", webm_vtt.to_vec())]);
    let webm_files = build_with(&webm_course, &webm_media, Some(&KeptBytes)).expect("builds");
    let pkg = packaged_course(&webm_files);
    let (cues, cap_src) = match &pkg.scenes[0].slides[0].objects[0].kind {
        coursecraft_course::ObjectKind::Video { cues, captions, .. } => {
            (cues.clone(), captions.clone().expect("captions"))
        }
        other => panic!("expected video: {other:?}"),
    };
    let cue_ids: Vec<&str> = cues.iter().map(|c| c.id.as_str()).collect();
    assert_eq!(
        cue_ids,
        vec!["kept"],
        "trailing cues must be dropped: {cues:?}"
    );
    let cap_text = std::str::from_utf8(
        &file(&webm_files, &format!("media/{cap_src}"))
            .expect("converted captions")
            .bytes,
    )
    .expect("utf8");
    assert!(cap_text.contains("Kept"), "{cap_text}");
    assert!(
        !cap_text.contains("AfterEnd"),
        "caption past silent webm end must be dropped: {cap_text}"
    );
}
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn huntm109_c_damaged_cache_entry_ships_broken_clip() {
    use coursecraft_video::mp4::{AudioSettings, Mp4Settings, Mp4Writer};
    let base =
        std::env::temp_dir().join(format!("coursecraft-hunt-c-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("dir");
    let source = base.join("in.mp4");
    let mut writer = Mp4Writer::create(
        &source,
        Mp4Settings {
            width: 64,
            height: 48,
            fps: 10,
            audio: Some(AudioSettings {
                sample_rate: 48_000,
                channels: 2,
            }),
            video_bitrate_bps: 500_000,
        },
    )
    .expect("writer");
    for i in 0..20u64 {
        let mut rgba = Vec::with_capacity(64 * 48 * 4);
        for _ in 0..64 * 48 {
            rgba.extend_from_slice(&[200, 30, 30, 255]);
        }
        writer.write_audio(&[0i16; 9600], i * 100).expect("audio");
        writer.write_frame(&rgba, i * 100).expect("frame");
    }
    writer.finish().expect("finish");
    let bytes: Arc<[u8]> = Arc::from(std::fs::read(&source).expect("read").as_slice());

    let mut course = minimal_course("Damaged cache");
    course.scenes[0].slides[0].objects.push(video_with(
        "v1",
        "clip.mp4",
        serde_json::json!({ "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] }),
    ));
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let media = media_of(&[("clip.mp4", bytes.to_vec())]);
    let cache = base.join("cache");

    let first =
        build_with(&course, &media, Some(&CachedTranscoder::new(&cache))).expect("first publish");
    let first_clip = file(&first, "media/clip-cc.mp4").expect("rendered clip");
    assert!(first_clip.bytes.len() > 1000, "first render is real");

    // Damage the cache entry (zero bytes, as from a failed disk write or cleanup).
    let mut damaged = 0usize;
    for entry in std::fs::read_dir(&cache).expect("cache") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) == Some("mp4") {
            std::fs::write(&path, b"").expect("truncate cache entry");
            damaged += 1;
        }
    }
    assert_eq!(damaged, 1, "one cached rendered clip");

    // Publishing again must not silently ship the damaged (empty) cache entry.
    match build_with(&course, &media, Some(&CachedTranscoder::new(&cache))) {
        Err(_) => {}
        Ok(second) => {
            let clip = file(&second, "media/clip-cc.mp4").expect("rendered clip in second package");
            assert!(
                clip.bytes.len() > 1000,
                "damaged cache entry shipped as the rendered clip ({} bytes)",
                clip.bytes.len()
            );
        }
    }
    let _ = std::fs::remove_dir_all(&base);
}

/// A cue at a cut clip's trim end fires in the original (the runtime scans a
/// report past the trim end up to it and fires it before media_ends). In the
/// published course the cue sits at the rendered file's end, under a trim
/// ending there. A published host that reports positions up to the last
/// frame and then ends (the web element reports no position once ended)
/// never reports at the file's end, so the end itself must fire the cue
/// and its trigger.
#[test]
fn huntm109_d_published_cue_at_cut_clip_end_is_lost() {
    use coursecraft_course::{Event, Value};
    use coursecraft_logic::{Effect, Input, Player};

    let mut course = minimal_course("Cut clip end cue");
    course.variables = vec![
        coursecraft_course::VariableDef {
            name: "end_cue".into(),
            value: Value::Number(0.0),
        },
        coursecraft_course::VariableDef {
            name: "ended".into(),
            value: Value::Number(0.0),
        },
    ];
    course.scenes[0].slides[0].duration_ms = 60_000;
    course.scenes[0].slides[0].objects.push(video_with(
        "vid",
        "clip.mp4",
        serde_json::json!({
            "autoplay": true,
            "trim": { "start_ms": 1000, "end_ms": 5000 },
            "cuts": [{ "start_ms": 2000, "end_ms": 3000 }],
            "cues": [{ "id": "last", "at_ms": 5000.0, "name": "Last" }]
        }),
    ));
    course.scenes[0].slides[0].triggers.push(
        serde_json::from_value(serde_json::json!({
            "when": { "event": "cue_reached", "object": "vid", "cue": "last" },
            "action": { "action": "set_variable", "variable": "end_cue", "op": "add", "value": 1 }
        }))
        .expect("cue trigger"),
    );
    course.scenes[0].slides[0].triggers.push(
        serde_json::from_value(serde_json::json!({
            "when": { "event": "media_ends", "object": "vid" },
            "action": { "action": "set_variable", "variable": "ended", "op": "add", "value": 1 }
        }))
        .expect("end trigger"),
    );
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let media = media_of(&[("clip.mp4", b"not really a video".to_vec())]);
    let files = build_with(&course, &media, Some(&KeptBytes)).expect("builds");
    let packaged = packaged_course(&files);

    let cue_ids = |fx: &[Effect]| -> Vec<String> {
        fx.iter()
            .filter_map(|e| match e {
                Effect::CueReached { cue, .. } => Some(cue.clone()),
                _ => None,
            })
            .collect()
    };

    // Original: a report past the trim end (the original file is longer)
    // fires the cue at trim end, then ends the clip.
    let mut original = Player::new(&course).expect("original");
    original.handle(&Input::Start);
    let fx = original.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 5016.0,
    });
    assert_eq!(cue_ids(&fx), vec!["last".to_owned()], "{fx:?}");
    assert_eq!(
        original.state().variables.get("end_cue"),
        Some(&Value::Number(1.0))
    );

    // Published: the rendered clip is 3000 ms long with the cue at 3000.
    // A host reports the last frame just before the end, then the end.
    let published_video = packaged.scenes[0].slides[0]
        .objects
        .iter()
        .find_map(|o| match &o.kind {
            coursecraft_course::ObjectKind::Video {
                trim, cuts, cues, ..
            } => Some((*trim, cuts.clone(), cues.clone())),
            _ => None,
        })
        .expect("published video");
    assert_eq!(
        published_video.0,
        Some(coursecraft_course::Trim {
            start_ms: 0,
            end_ms: Some(3000)
        }),
        "a rendered video with cues keeps a trim to its rendered length"
    );
    assert!(published_video.1.is_empty(), "cuts are cleared");
    assert_eq!(
        published_video.2.first().map(|c| (c.id.as_str(), c.at_ms)),
        Some(("last", 3000.0)),
        "cue sits at the rendered clip end"
    );
    let mut published = Player::new(&packaged).expect("published");
    published.handle(&Input::Start);
    published.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 2990.0,
    });
    published.handle(&Input::MediaEnded {
        object: "vid".into(),
    });
    assert_eq!(
        published.state().variables.get("end_cue"),
        Some(&Value::Number(1.0)),
        "the published course must fire the cue the original fires"
    );
    let _ = published.state().variables.get("ended");
    let _ = Event::MediaEnds {
        object: "vid".into(),
    };
}

/// A cut clip whose timing starts late: one slide tick past its kept end
/// makes the runtime start it with a seek to its effective end. The original
/// keeps trim, so the seek lands inside the original file and the next report
/// fires every kept cue before the end. The published course's rendered
/// trim ends at the rendered length, so the runtime seeks to that end;
/// the host ends it at once with no position report, and the end must
/// still fire every cue the original fires.
#[test]
fn huntm109_d_published_late_start_past_cut_clip_end_drops_every_cue() {
    use coursecraft_course::Value;
    use coursecraft_logic::{Effect, Input, Player};

    let mut course = minimal_course("Late cut clip");
    course.variables = vec![coursecraft_course::VariableDef {
        name: "hits".into(),
        value: Value::Number(0.0),
    }];
    course.scenes[0].slides[0].duration_ms = 60_000;
    let mut obj = video_with(
        "vid",
        "clip.mp4",
        serde_json::json!({
            "autoplay": true,
            "trim": { "start_ms": 1000, "end_ms": 5000 },
            "cuts": [{ "start_ms": 2000, "end_ms": 3000 }],
            "cues": [
                { "id": "a", "at_ms": 1500.0, "name": "A" },
                { "id": "b", "at_ms": 3000.0, "name": "B" },
                { "id": "c", "at_ms": 4000.0, "name": "C" },
                { "id": "d", "at_ms": 5000.0, "name": "D" }
            ]
        }),
    );
    obj.timing = coursecraft_course::Timing {
        start_ms: 5000,
        end_ms: None,
    };
    course.scenes[0].slides[0].objects.push(obj);
    for cue in ["a", "b", "c", "d"] {
        course.scenes[0].slides[0].triggers.push(
            serde_json::from_value(serde_json::json!({
                "when": { "event": "cue_reached", "object": "vid", "cue": cue },
                "action": { "action": "set_variable", "variable": "hits", "op": "add", "value": 1 }
            }))
            .expect("trigger"),
        );
    }
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let media = media_of(&[("clip.mp4", b"not really a video".to_vec())]);
    let files = build_with(&course, &media, Some(&KeptBytes)).expect("builds");
    let packaged = packaged_course(&files);

    // Original: a long tick starts the clip at elapsed 5000 ms -> file 5000.
    let mut original = Player::new(&course).expect("original");
    original.handle(&Input::Start);
    let fx = original.handle(&Input::Tick { ms: 10_000 });
    assert!(
        fx.iter().any(|e| matches!(
            e,
            Effect::MediaSeek { object, ms: 5000 } if object == "vid"
        )),
        "original starts at its effective end: {fx:?}"
    );
    // The host reports a position just past the original clip end.
    original.handle(&Input::MediaTime {
        object: "vid".into(),
        at_ms: 5016.0,
    });

    // Published: same tick, but the rendered trim ends at 3000 ms, so the
    // start seek lands on the rendered clip's end.
    let mut published = Player::new(&packaged).expect("published");
    published.handle(&Input::Start);
    let fx = published.handle(&Input::Tick { ms: 10_000 });
    assert!(
        fx.iter().any(|e| matches!(
            e,
            Effect::MediaSeek { object, ms: 3000 } if object == "vid"
        )),
        "published starts at its rendered end: {fx:?}"
    );
    // The desktop/web host reports it ended at once, with no position
    // report.
    published.handle(&Input::MediaEnded {
        object: "vid".into(),
    });
    assert_eq!(
        published.state().variables.get("hits"),
        original.state().variables.get("hits"),
        "published course must fire the same cues as the original"
    );
}

/// A rendered video with no cues keeps no trim, and neither does one
/// whose cues all vanished with a removed part: only a rendered video
/// that keeps cues gets the rendered-length trim.
#[test]
fn m109_b5_published_cut_video_without_kept_cues_keeps_no_trim() {
    for (label, extra) in [
        (
            "no cues",
            serde_json::json!({ "cuts": [{ "start_ms": 2000, "end_ms": 3000 }] }),
        ),
        (
            "cue only in the removed part",
            serde_json::json!({
                "trim": { "start_ms": 1000, "end_ms": 5000 },
                "cuts": [{ "start_ms": 2000, "end_ms": 3000 }],
                "cues": [{ "id": "gone", "at_ms": 2500.0, "name": "Gone" }]
            }),
        ),
    ] {
        let mut course = minimal_course(label);
        course.scenes[0].slides[0]
            .objects
            .push(video_with("vid", "clip.mp4", extra));
        with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
        let media = media_of(&[("clip.mp4", b"not really a video".to_vec())]);
        let files = build_with(&course, &media, Some(&KeptBytes)).expect("builds");
        let packaged = packaged_course(&files);
        let (trim, cues_empty) = packaged.scenes[0].slides[0]
            .objects
            .iter()
            .find_map(|o| match &o.kind {
                coursecraft_course::ObjectKind::Video { trim, cues, .. } => {
                    Some((*trim, cues.is_empty()))
                }
                _ => None,
            })
            .expect("published video");
        assert_eq!(trim, None, "{label}: no trim without kept cues");
        assert!(cues_empty, "{label}");
    }
}

/// The damaged-cache rule applies to uncut transcodes too: garbage of a
/// plausible length in an audio cache entry is re-encoded, not shipped.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m109_b5_damaged_cache_entry_for_uncut_audio_is_reencoded() {
    let base =
        std::env::temp_dir().join(format!("coursecraft-b5-uncut-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("dir");
    let mut course = minimal_course("Damaged uncut cache");
    course.scenes[0].slides[0]
        .objects
        .push(audio("a1", "voice.wav"));
    with_output(&mut course, high());
    let media = media_of(&[("voice.wav", tone_wav())]);
    let cache = base.join("cache");
    let first =
        build_with(&course, &media, Some(&CachedTranscoder::new(&cache))).expect("first publish");
    let first_clip = file(&first, "media/voice.m4a").expect("encoded sound");
    assert!(first_clip.bytes.len() > 1000, "first encode is real");

    let mut damaged = 0usize;
    for entry in std::fs::read_dir(&cache).expect("cache") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) == Some("m4a") {
            let len = std::fs::metadata(&path).expect("metadata").len() as usize;
            std::fs::write(&path, vec![b'x'; len]).expect("replace with garbage");
            damaged += 1;
        }
    }
    assert_eq!(damaged, 1, "one cached encoded sound");

    let second =
        build_with(&course, &media, Some(&CachedTranscoder::new(&cache))).expect("second publish");
    let clip = file(&second, "media/voice.m4a").expect("encoded sound in second package");
    assert_eq!(clip.bytes, first_clip.bytes, "garbage entry was re-encoded");
    let _ = std::fs::remove_dir_all(&base);
}

/// Faststart MP4 puts `ftyp` + `moov` at the front and `mdat` at the end.
/// Truncating a cached cut `.mp4` in half leaves `moov` intact while cutting
/// off sample data in `mdat`; `CachedTranscoder` must discard and re-encode it.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m109_b5_truncated_faststart_mp4_cache_entry_is_reencoded() {
    use coursecraft_video::mp4::{AudioSettings, Mp4Settings, Mp4Writer};
    let base = std::env::temp_dir().join(format!(
        "coursecraft-b5-truncated-faststart-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("dir");
    let source = base.join("in.mp4");
    let mut writer = Mp4Writer::create(
        &source,
        Mp4Settings {
            width: 64,
            height: 48,
            fps: 10,
            audio: Some(AudioSettings {
                sample_rate: 48_000,
                channels: 2,
            }),
            video_bitrate_bps: 500_000,
        },
    )
    .expect("writer");
    for i in 0..20u64 {
        let mut rgba = Vec::with_capacity(64 * 48 * 4);
        let r = ((i * 12) % 255) as u8;
        for _ in 0..64 * 48 {
            rgba.extend_from_slice(&[r, 80, 160, 255]);
        }
        writer.write_audio(&[0i16; 9600], i * 100).expect("audio");
        writer.write_frame(&rgba, i * 100).expect("frame");
    }
    writer.finish().expect("finish");
    let bytes: Arc<[u8]> = Arc::from(std::fs::read(&source).expect("read").as_slice());

    let mut course = minimal_course("Truncated faststart cache");
    course.scenes[0].slides[0].objects.push(video_with(
        "v1",
        "clip.mp4",
        serde_json::json!({ "cuts": [{ "start_ms": 1000, "end_ms": 2000 }] }),
    ));
    with_output(&mut course, Some(OutputQuality::preset(Preset::Original)));
    let media = media_of(&[("clip.mp4", bytes.to_vec())]);
    let cache = base.join("cache");

    let first =
        build_with(&course, &media, Some(&CachedTranscoder::new(&cache))).expect("first publish");
    let first_clip = file(&first, "media/clip-cc.mp4").expect("rendered clip");
    assert!(first_clip.bytes.len() > 2000, "first render is real");

    // Truncate the cached faststart MP4 to half its length, leaving ftyp+moov
    // intact while chopping off sample bytes inside mdat.
    let mut truncated = 0usize;
    for entry in std::fs::read_dir(&cache).expect("cache") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) == Some("mp4") {
            let full = std::fs::read(&path).expect("read cached mp4");
            let half = full.len() / 2;
            assert!(
                craft_audio::craft_media::isobmff::open(&full[..half]).is_ok(),
                "half-truncated faststart mp4 still parses moov"
            );
            std::fs::write(&path, &full[..half]).expect("write truncated cache entry");
            truncated += 1;
        }
    }
    assert_eq!(truncated, 1, "one cached rendered clip");

    let second =
        build_with(&course, &media, Some(&CachedTranscoder::new(&cache))).expect("second publish");
    let second_clip = file(&second, "media/clip-cc.mp4").expect("re-encoded clip");
    assert_eq!(
        second_clip.bytes, first_clip.bytes,
        "truncated faststart cache entry must be discarded and re-encoded"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// B6/F1: a cut wholly past the real file end (3 s WAV, cut [9000, 10000))
/// must not be silently shipped in the published course: the clip ships
/// as it is and the stale cut is stripped. A zero-data WAV counts as an
/// unknown length, so its cut is encoded for real and the empty file
/// stops the publish naming the clip instead of shipping unchanged.
#[test]
fn m109_b6_publish_strips_a_cut_past_the_file_end_and_ships_the_clip() {
    let mut course = minimal_course("Past-end cut");
    course.scenes[0].slides[0].objects.push(audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({ "cuts": [{ "start_ms": 9000, "end_ms": 10000 }] }),
    ));
    let media = media_of(&[("voice.wav", ladder_wav())]);
    let files = build_with(&course, &media, None).expect("builds");
    let packaged = packaged_course(&files);
    let (_, cuts) = packaged.scenes[0].slides[0]
        .objects
        .iter()
        .find_map(|o| match &o.kind {
            coursecraft_course::ObjectKind::Audio { src, cuts, .. } => {
                Some((src.clone(), cuts.clone()))
            }
            _ => None,
        })
        .expect("published audio");
    assert!(
        cuts.is_empty(),
        "stale cut stripped from published course: {cuts:?}"
    );
    assert!(
        files.iter().any(|f| f.path.starts_with("media/voice")),
        "clip ships as it is: {:?}",
        files.iter().map(|f| f.path.clone()).collect::<Vec<_>>()
    );

    // Zero-data WAV: header only, no samples.
    let mut empty_wav = tone_wav();
    empty_wav.truncate(44);
    empty_wav[40..44].copy_from_slice(&0u32.to_le_bytes());
    empty_wav[4..8].copy_from_slice(&36u32.to_le_bytes());
    let mut course = minimal_course("Empty wav");
    course.scenes[0].slides[0].objects.push(audio_with(
        "a1",
        "voice.wav",
        serde_json::json!({ "cuts": [{ "start_ms": 100, "end_ms": 200 }] }),
    ));
    let media = media_of(&[("voice.wav", empty_wav)]);
    let err = build_with(&course, &media, None).expect_err("empty clip with a cut must stop");
    assert!(
        matches!(&err, PublishError::CutEncode { src, .. } if src == "voice.wav"),
        "publish names the clip: {err:?}"
    );
}

/// B6/F5: on a cache hit the second publish must not report an encoding
/// start for the clip (no Transcoding event at 0 done for its file).
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn m109_b6_second_publish_cache_hit_reports_no_encoding_start() {
    let base = std::env::temp_dir().join(format!("coursecraft-b6-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(&base).expect("dir");
    let mut course = minimal_course("Cache hit");
    course.scenes[0].slides[0]
        .objects
        .push(audio("a1", "voice.wav"));
    with_output(&mut course, high());
    let media = media_of(&[("voice.wav", tone_wav())]);
    let cache = base.join("cache");
    let transcoder = CachedTranscoder::new(&cache);
    let build = |events: &RefCell<Vec<PublishProgress>>| {
        let json = course.to_json().expect("json");
        let resolve = |src: &str| media.get(src).cloned();
        let player = fake_player();
        let progress = |p: &PublishProgress| {
            events.borrow_mut().push(p.clone());
        };
        let input = PackageInput {
            course: &course,
            course_json: &json,
            player_files: &player,
            media: &resolve,
            transcoder: Some(&transcoder as &dyn MediaTranscoder),
            progress: Some(&progress),
            cancel: None,
        };
        build_package(&input).expect("builds")
    };
    let first_events = RefCell::new(Vec::new());
    let _ = build(&first_events);
    let second_events = RefCell::new(Vec::new());
    let _ = build(&second_events);
    let events = second_events.borrow();
    assert!(
        !events.iter().any(|e| {
            e.phase == PublishPhase::Transcoding
                && e.done_files == 0
                && e.current.as_deref() == Some("voice.wav")
        }),
        "cache hit reported an encoding start: {events:?}"
    );
    assert!(
        events
            .iter()
            .any(|e| e.cached && e.current.as_deref() == Some("voice.wav")),
        "cache hit reported as reused: {events:?}"
    );
    let _ = std::fs::remove_dir_all(&base);
}
