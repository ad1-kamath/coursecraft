//! Tests for `batch`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::{Path, PathBuf};

use coursecraft_course::Course;
use coursecraft_format::{open_project, save_project};

use crate::batch::{BatchArgs, run_batch};

const HELLO: &str = include_str!("../../../examples/hello-course/course.json");
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n-old-picture-bytes";

fn scratch(sub: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/batch-tests")
        .join(sub);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn script(dir: &Path, json: &str) -> PathBuf {
    let path = dir.join("script.json");
    std::fs::write(&path, json).unwrap();
    path
}

fn make(dir: &Path, name: &str, media: &[(String, Vec<u8>)]) -> PathBuf {
    let course = Course::from_json(HELLO).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, save_project(&course, media).unwrap()).unwrap();
    path
}

fn args(script: PathBuf, courses: Vec<PathBuf>) -> BatchArgs {
    BatchArgs {
        script,
        courses,
        dir: None,
        in_place: false,
        out_dir: None,
        publish: None,
        publish_dir: None,
        player: None,
        replace_media: Vec::new(),
        dry_run: false,
    }
}

fn title_of(path: &Path) -> String {
    open_project(&std::fs::read(path).unwrap())
        .unwrap()
        .course
        .title
}

fn failed(code: std::process::ExitCode) -> bool {
    format!("{code:?}") != format!("{:?}", std::process::ExitCode::SUCCESS)
}

const RENAME: &str = r#"[{"command":"course.set_title","params":{"title":"Renamed"}}]"#;

#[test]
fn a_failing_course_is_not_written_and_the_rest_are() {
    let dir = scratch("fail");
    let a = make(&dir, "a.ccraft", &[]);
    let b = make(&dir, "b.ccraft", &[]);
    let bad = dir.join("bad.ccraft");
    std::fs::write(&bad, b"not a zip").unwrap();
    let out = dir.join("out");
    let mut job = args(script(&dir, RENAME), vec![a, bad, b]);
    job.out_dir = Some(out.clone());
    let code = run_batch(&job).unwrap();
    assert!(failed(code), "one course failed, so the exit is 1");
    assert_eq!(title_of(&out.join("a.ccraft")), "Renamed");
    assert_eq!(title_of(&out.join("b.ccraft")), "Renamed");
    assert!(!out.join("bad.ccraft").exists());
}

#[test]
fn in_place_saves_changes_and_a_second_run_changes_nothing() {
    let dir = scratch("inplace");
    let a = make(&dir, "a.ccraft", &[]);
    let mut job = args(script(&dir, RENAME), vec![a.clone()]);
    job.in_place = true;
    assert!(!failed(run_batch(&job).unwrap()));
    assert_eq!(title_of(&a), "Renamed");
    let before = std::fs::read(&a).unwrap();
    assert!(!failed(run_batch(&job).unwrap()));
    assert_eq!(std::fs::read(&a).unwrap(), before, "no change, no write");
    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains("batch-tmp"))
        .collect();
    assert!(leftovers.is_empty());
}

#[test]
fn dry_run_writes_nothing() {
    let dir = scratch("dry");
    let a = make(&dir, "a.ccraft", &[]);
    let before = std::fs::read(&a).unwrap();
    let mut job = args(script(&dir, RENAME), vec![a.clone()]);
    job.dry_run = true;
    assert!(!failed(run_batch(&job).unwrap()));
    assert_eq!(std::fs::read(&a).unwrap(), before);
}

#[test]
fn an_output_choice_is_required_and_exclusive() {
    let dir = scratch("choice");
    let a = make(&dir, "a.ccraft", &[]);
    let s = script(&dir, RENAME);
    assert!(run_batch(&args(s.clone(), vec![a.clone()])).is_err());
    let mut both = args(s, vec![a]);
    both.in_place = true;
    both.out_dir = Some(dir.join("o"));
    assert!(run_batch(&both).is_err());
}

#[test]
fn dir_takes_every_course_directly_inside() {
    let dir = scratch("dir");
    let inbox = dir.join("inbox");
    std::fs::create_dir_all(&inbox).unwrap();
    make(&inbox, "one.ccraft", &[]);
    make(&inbox, "two.ccraft", &[]);
    std::fs::write(inbox.join("notes.txt"), "x").unwrap();
    let mut job = args(script(&dir, RENAME), Vec::new());
    job.dir = Some(inbox.clone());
    job.in_place = true;
    assert!(!failed(run_batch(&job).unwrap()));
    assert_eq!(title_of(&inbox.join("one.ccraft")), "Renamed");
    assert_eq!(title_of(&inbox.join("two.ccraft")), "Renamed");
}

#[test]
fn replace_media_swaps_bytes_for_the_same_kind_only() {
    let dir = scratch("media");
    let media = vec![("logo.png".to_owned(), PNG.to_vec())];
    let a = make(&dir, "a.ccraft", &media);
    let new_png = dir.join("new.png");
    std::fs::write(&new_png, b"\x89PNG\r\n\x1a\n-new-picture-bytes").unwrap();
    let wav = dir.join("sound.wav");
    std::fs::write(&wav, b"RIFF\0\0\0\0WAVEfmt ").unwrap();
    let s = script(&dir, "[]");

    let mut wrong = args(s.clone(), vec![a.clone()]);
    wrong.in_place = true;
    wrong.replace_media = vec![format!("logo.png={}", wav.display())];
    assert!(failed(run_batch(&wrong).unwrap()), "audio for an image");
    assert_eq!(
        open_project(&std::fs::read(&a).unwrap()).unwrap().media[0].1,
        PNG
    );

    let mut right = args(s, vec![a.clone()]);
    right.in_place = true;
    right.replace_media = vec![format!("logo.png={}", new_png.display())];
    assert!(!failed(run_batch(&right).unwrap()));
    let project = open_project(&std::fs::read(&a).unwrap()).unwrap();
    assert_eq!(project.media[0].0, "logo.png");
    assert!(project.media[0].1.ends_with(b"new-picture-bytes"));
}

/// A WAV of `seconds` seconds (44.1 kHz stereo 16-bit), for probing.
fn wav(seconds: u32) -> Vec<u8> {
    let rate: u32 = 44_100;
    let frames = rate as usize * seconds as usize;
    let mut data = Vec::with_capacity(frames * 4);
    for i in 0..frames {
        let t = i as f32 / rate as f32;
        let s = ((t * 440.0 * std::f32::consts::TAU).sin() * 12_000.0) as i16;
        data.extend_from_slice(&s.to_le_bytes());
        data.extend_from_slice(&s.to_le_bytes());
    }
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&rate.to_le_bytes());
    out.extend_from_slice(&(rate * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// B6/F2: `batch --replace-media` fits the clip to the replacement file:
/// a cut wholly past the new 1 s file drops and the trim clamps to it,
/// instead of the stale values riding along.
#[test]
fn m109_b6_batch_replace_media_fits_cuts_and_trim_to_the_new_file() {
    let dir = scratch("m109-b6-replace");
    let text = r#"{"schema_version":1,"id":"replace-course","title":"Replace course","scenes":[{"id":"sc1","title":"Scene 1","slides":[{"id":"slide1","title":"Listen","duration_ms":600000,"objects":[{"id":"audio1","kind":{"type":"audio","src":"voice.wav","trim":{"start_ms":0,"end_ms":3000},"cuts":[{"start_ms":1500,"end_ms":2500}]},"frame":{"x":80,"y":120,"w":640,"h":360}}]}]}]}"#;
    let course = Course::from_json(text).unwrap();
    let path = dir.join("a.ccraft");
    std::fs::write(
        &path,
        save_project(&course, &[("voice.wav".to_owned(), wav(3))]).unwrap(),
    )
    .unwrap();
    let shorter = dir.join("shorter.wav");
    std::fs::write(&shorter, wav(1)).unwrap();
    let mut job = args(script(&dir, "[]"), vec![path.clone()]);
    job.in_place = true;
    job.replace_media = vec![format!("voice.wav={}", shorter.display())];
    assert!(!failed(run_batch(&job).unwrap()));
    let project = open_project(&std::fs::read(&path).unwrap()).unwrap();
    let slide = project.course.scenes[0].slides[0].clone();
    let object = slide.object("audio1").unwrap().0.clone();
    match &object.kind {
        coursecraft_course::ObjectKind::Audio { trim, cuts, .. } => {
            assert!(cuts.is_empty(), "past-end cut dropped: {cuts:?}");
            assert_eq!(
                trim.map(|t| t.end_ms),
                Some(Some(1000)),
                "trim clamped to the new file: {trim:?}"
            );
        }
        other => panic!("expected audio, got {other:?}"),
    }
}

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn collect(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|e| e == ext))
        .collect();
    found.sort();
    found
}

/// Engine command ids a text uses: every `"command": "x"` value, and every
/// backticked `group.name` whose group is a real command group and that is
/// not a file name.
fn command_ids(text: &str, groups: &std::collections::BTreeSet<&str>) -> Vec<String> {
    let mut ids = Vec::new();
    let quoted: Vec<&str> = text.split('"').collect();
    for window in quoted.windows(3) {
        if window[0] == "command" && window[1].trim() == ":" {
            ids.push(window[2].to_owned());
        }
    }
    for (i, part) in text.split('`').enumerate() {
        let Some((group, name)) = part.split_once('.') else {
            continue;
        };
        let word = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_lowercase() || c == '_' || c.is_ascii_digit())
        };
        let file = matches!(
            name,
            "json" | "csv" | "md" | "png" | "ccraft" | "xlf" | "xliff" | "txt" | "pdf" | "mp4"
        );
        if i % 2 == 1 && word(group) && word(name) && !file && groups.contains(group) {
            ids.push(part.to_owned());
        }
    }
    ids
}

#[test]
fn recipes_and_batch_examples_only_use_real_commands() {
    let registry = coursecraft_engine::registry();
    let known: std::collections::BTreeSet<&str> = registry.iter().map(|c| c.id).collect();
    let groups: std::collections::BTreeSet<&str> = known
        .iter()
        .filter_map(|id| id.split_once('.').map(|(g, _)| g))
        .collect();
    let mut checked = 0;
    let mut files = collect(&root().join("docs/recipes"), "md");
    files.extend(collect(&root().join("examples/batch"), "json"));
    assert!(files.len() >= 7, "recipes and batch examples exist");
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap();
        for id in command_ids(&text, &groups) {
            assert!(
                known.contains(id.as_str()),
                "{}: unknown command {id}",
                file.display()
            );
            checked += 1;
        }
    }
    assert!(checked >= 8, "the scan found the commands ({checked})");
}

#[test]
fn the_batch_examples_run() {
    let dir = scratch("examples");
    let a = make(&dir, "a.ccraft", &[("logo.png".to_owned(), PNG.to_vec())]);
    for name in ["rebrand", "policy-date", "set-logo"] {
        let script = root().join(format!("examples/batch/{name}.json"));
        let mut job = args(script, vec![a.clone()]);
        job.dry_run = true;
        assert!(!failed(run_batch(&job).unwrap()), "{name}");
    }
}

#[test]
fn iso_bmff_brand_tells_audio_and_images_from_video() {
    use crate::batch::{MediaKind, kind_from_bytes};
    let boxed = |brand: &[u8; 4]| {
        let mut bytes = vec![0, 0, 0, 0x18];
        bytes.extend_from_slice(b"ftyp");
        bytes.extend_from_slice(brand);
        bytes
    };
    assert_eq!(kind_from_bytes(&boxed(b"M4A ")), Some(MediaKind::Audio));
    assert_eq!(kind_from_bytes(&boxed(b"avif")), Some(MediaKind::Image));
    assert_eq!(kind_from_bytes(&boxed(b"heic")), Some(MediaKind::Image));
    assert_eq!(kind_from_bytes(&boxed(b"isom")), Some(MediaKind::Video));
    assert_eq!(kind_from_bytes(&boxed(b"mp42")), Some(MediaKind::Video));
}

#[test]
fn a_font_can_replace_a_font_but_not_a_picture() {
    let dir = scratch("replace-other");
    let font = vec![("fonts/body.ttf".to_owned(), b"OLD-FONT-BYTES".to_vec())];
    let pic = vec![("pic.png".to_owned(), PNG.to_vec())];
    let mut media = font;
    media.extend(pic);
    let course = make(&dir, "lesson.ccraft", &media);
    let new_font = dir.join("new.ttf");
    std::fs::write(&new_font, b"NEW-FONT-BYTES").unwrap();
    let script = script(&dir, "[]");

    let mut a = args(script.clone(), vec![course.clone()]);
    a.in_place = true;
    a.replace_media = vec![format!("fonts/body.ttf={}", new_font.display())];
    assert!(!failed(run_batch(&a).unwrap()), "font for font is allowed");
    let project = open_project(&std::fs::read(&course).unwrap()).unwrap();
    let swapped = project
        .media
        .iter()
        .find(|(name, _)| name == "fonts/body.ttf")
        .unwrap();
    assert_eq!(swapped.1, b"NEW-FONT-BYTES");

    let mut b = args(script, vec![course]);
    b.in_place = true;
    b.replace_media = vec![format!("pic.png={}", new_font.display())];
    assert!(
        failed(run_batch(&b).unwrap()),
        "a font cannot replace a picture"
    );
}

#[test]
fn colliding_package_names_each_get_their_own_file() {
    use crate::batch::unique_package_path;
    let mut taken = std::collections::HashSet::new();
    let a = unique_package_path(PathBuf::from("out/lesson.zip"), &mut taken);
    let b = unique_package_path(PathBuf::from("out/lesson.zip"), &mut taken);
    let c = unique_package_path(PathBuf::from("out/lesson.zip"), &mut taken);
    assert_eq!(a, PathBuf::from("out/lesson.zip"));
    assert_eq!(b, PathBuf::from("out/lesson-2.zip"));
    assert_eq!(c, PathBuf::from("out/lesson-3.zip"));
}

#[test]
fn m52_b20_batch_keeps_sibling_media_for_renamed_json_files() {
    let dir = scratch("m52-b20-renamed-json-media");
    let in_dir = dir.join("in");
    std::fs::create_dir_all(in_dir.join("media")).unwrap();
    let mut course = Course::from_json(HELLO).unwrap();
    let mut img = course.scenes[0].slides[0].objects[0].clone();
    img.id = "pic".to_owned();
    img.kind = coursecraft_course::ObjectKind::Image {
        zoomable: false,
        adjust: None,
        reflection: None,
        soft_edge: None,
        effect_3d: None,
        frame: None,
        src: "pic.png".to_owned(),
        alt: "Pic".to_owned(),
        crop: None,
        outline: None,
        shape: None,
        compression: None,
    };
    course.scenes[0].slides[0].objects.push(img);

    let lesson_json = in_dir.join("lesson1.json");
    std::fs::write(&lesson_json, course.to_json().unwrap()).unwrap();
    std::fs::write(in_dir.join("media/pic.png"), PNG).unwrap();

    let new_png_bytes = b"\x89PNG\r\n\x1a\n-replaced-picture-bytes";
    let replacement = dir.join("new_pic.png");
    std::fs::write(&replacement, new_png_bytes).unwrap();

    let script_path = script(&dir, RENAME);
    let out_dir = dir.join("out");

    // 1) --out-dir preserves sibling media
    let mut out_job = args(script_path.clone(), vec![lesson_json.clone()]);
    out_job.out_dir = Some(out_dir.clone());
    assert!(!failed(run_batch(&out_job).unwrap()));
    assert_eq!(std::fs::read(out_dir.join("media/pic.png")).unwrap(), PNG);

    // 2) --in-place with --replace-media updates sibling media
    let mut in_place_job = args(script_path, vec![lesson_json.clone()]);
    in_place_job.in_place = true;
    in_place_job.replace_media = vec![format!("pic.png={}", replacement.display())];
    assert!(!failed(run_batch(&in_place_job).unwrap()));
    assert_eq!(
        std::fs::read(in_dir.join("media/pic.png")).unwrap(),
        new_png_bytes
    );
}

#[test]
fn m52_b20_main_with_args_help_returns_without_process_exit() {
    let code = crate::main_with_args(["coursecraft-cli".into(), "--help".into()]);
    assert_eq!(code, std::process::ExitCode::SUCCESS);
}

#[test]
fn m54_i11_publish_zip_batch_writes_atomically_without_leaving_temp_files() {
    let dir = scratch("m54-i11-batch-zip");
    let a = make(&dir, "a.ccraft", &[]);
    let player_dir = dir.join("fake-player");
    std::fs::create_dir_all(&player_dir).unwrap();
    std::fs::write(
        player_dir.join("index.html"),
        "<!doctype html><html></html>",
    )
    .unwrap();

    let pub_dir = dir.join("published");
    std::fs::create_dir_all(&pub_dir).unwrap();
    let target_zip = pub_dir.join("a.zip");
    std::fs::write(&target_zip, b"stale-zip").unwrap();

    let mut job = args(script(&dir, RENAME), vec![a]);
    job.in_place = true;
    job.publish = Some(crate::StandardArg::Web);
    job.publish_dir = Some(pub_dir.clone());
    job.player = Some(player_dir);
    assert!(!failed(run_batch(&job).unwrap()));

    let bytes = std::fs::read(&target_zip).unwrap();
    let mut archive = coursecraft_pptx::zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
    assert!(archive.by_name("coursecraft-package.json").is_ok());

    let leftovers: Vec<_> = std::fs::read_dir(&pub_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
        .collect();
    assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");
}

#[test]
fn m54_i19_write_ccraft_archive_and_batch_stream_and_verify() {
    let dir = scratch("m54-i19-stream-ccraft");
    let course = Course::from_json(HELLO).unwrap();
    let media = vec![("pic.png".to_owned(), PNG.to_vec())];

    let archive_path = dir.join("course.ccraft");
    std::fs::write(&archive_path, b"corrupt-previous-ccraft").unwrap();
    crate::write_ccraft_archive(&archive_path, &course, &media).unwrap();

    let opened = open_project(&std::fs::read(&archive_path).unwrap()).unwrap();
    assert_eq!(opened.course.title, course.title);
    assert_eq!(opened.media, media);

    let mut job = args(script(&dir, RENAME), vec![archive_path.clone()]);
    job.in_place = true;
    assert!(!failed(run_batch(&job).unwrap()));

    let opened_after = open_project(&std::fs::read(&archive_path).unwrap()).unwrap();
    assert_eq!(opened_after.course.title, "Renamed");
    assert_eq!(opened_after.media, media);

    // A failed streaming save must preserve the previous archive and clean up its temp file.
    let saved_bytes = std::fs::read(&archive_path).unwrap();
    let bad_media = vec![("../escape.png".to_owned(), PNG.to_vec())];
    assert!(crate::write_ccraft_archive(&archive_path, &course, &bad_media).is_err());
    assert_eq!(std::fs::read(&archive_path).unwrap(), saved_bytes);

    let leftovers: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".tmp-"))
        .collect();
    assert!(leftovers.is_empty(), "leftover temp files: {leftovers:?}");
}

#[test]
fn m109_b6_batch_replace_media_png_emits_no_unknown_length_warning() {
    let dir = scratch("m109-b6-replace-png");
    let course = make(&dir, "logo.ccraft", &[("pic.png".to_owned(), PNG.to_vec())]);
    let new_png = dir.join("new.png");
    std::fs::write(&new_png, b"\x89PNG\r\n\x1a\n-replacement-png").unwrap();
    let empty_script = script(&dir, "[]");

    // 1) --dry-run
    let mut dry = args(empty_script.clone(), vec![course.clone()]);
    dry.dry_run = true;
    dry.replace_media = vec![format!("pic.png={}", new_png.display())];
    let mut dry_out = Vec::new();
    assert!(!failed(
        crate::batch::run_batch_to(&dry, &mut dry_out).unwrap()
    ));
    let dry_text = String::from_utf8(dry_out).unwrap();
    assert!(
        !dry_text.contains("length is unknown") && !dry_text.contains("removed parts and trim"),
        "PNG replacement must not warn about clip length in dry-run: {dry_text}"
    );

    // 2) real --in-place run
    let mut real = args(empty_script, vec![course]);
    real.in_place = true;
    real.replace_media = vec![format!("pic.png={}", new_png.display())];
    let mut real_out = Vec::new();
    assert!(!failed(
        crate::batch::run_batch_to(&real, &mut real_out).unwrap()
    ));
    let real_text = String::from_utf8(real_out).unwrap();
    assert!(
        !real_text.contains("length is unknown") && !real_text.contains("removed parts and trim"),
        "PNG replacement must not warn about clip length: {real_text}"
    );
}

#[test]
fn m109_b6_batch_publish_warns_about_past_end_cut_naming_clip() {
    let dir = scratch("m109-b6-publish-past-cut");
    let rate: u32 = 44_100;
    let data_len = (rate * 2 * 4) as usize;
    let mut wav = Vec::with_capacity(44 + data_len);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&(36 + data_len as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * 4).to_le_bytes());
    wav.extend_from_slice(&4u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data_len as u32).to_le_bytes());
    wav.resize(44 + data_len, 0);

    let course_json = r#"{"schema_version":1,"id":"past-cut","title":"Past Cut","scenes":[{"id":"sc1","title":"Scene 1","slides":[{"id":"s1","title":"Slide 1","duration_ms":10000,"objects":[{"id":"audio1","kind":{"type":"audio","src":"voice.wav","cuts":[{"start_ms":9000,"end_ms":10000}]},"frame":{"x":10,"y":10,"w":48,"h":48}}]}]}]}"#;
    let course = Course::from_json(course_json).unwrap();
    let archive = dir.join("past.ccraft");
    std::fs::write(
        &archive,
        save_project(&course, &[("voice.wav".to_owned(), wav)]).unwrap(),
    )
    .unwrap();

    let player_dir = dir.join("fake-player");
    std::fs::create_dir_all(&player_dir).unwrap();
    std::fs::write(
        player_dir.join("index.html"),
        "<!doctype html><html></html>",
    )
    .unwrap();
    let pub_dir = dir.join("published");
    std::fs::create_dir_all(&pub_dir).unwrap();

    let mut job = args(script(&dir, "[]"), vec![archive]);
    job.in_place = true;
    job.publish = Some(crate::StandardArg::Web);
    job.publish_dir = Some(pub_dir);
    job.player = Some(player_dir);

    let mut out = Vec::new();
    assert!(!failed(crate::batch::run_batch_to(&job, &mut out).unwrap()));
    let text = String::from_utf8(out).unwrap();
    assert!(
        text.contains("warning:") && text.contains("voice.wav") && text.contains("[9000, 10000)"),
        "batch --publish must warn about the stale cut naming the clip: {text}"
    );
}
